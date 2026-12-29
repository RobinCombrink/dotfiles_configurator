use {
    crate::{
        configuration::{
            Answer, ApplicationSource, ArchiveEntry, CloneDepth, CrateName, CrateVersion,
            DartPackage, GitHubAccount, GitHubRepository, GitReferenceName, Installer, Migration,
            PresenceCheck, ReleasedBinary, RepositoryClone, Shell, VariableName, VariableValue,
        },
        configuration_source::WriteSource,
        github::GitHubAccess,
        machine::{
            CommandOutput, ContentDigest, DisplacingInvocation, Downloaded, ElevatedBatch,
            ElevatedWork, Elevation, Exited, FileReadFailure, HeldReason, MemberInstall, OsError,
            Placement, PrivilegeRefusal, ProgramStartFailure, ReadInvocation, ReadMachine,
            RecordUntracking, Replacement, ReplacingInvocation, SUPERSEDED_SUFFIX, Tool,
            VERSION_REPORT_DEADLINE, VersionReportFailure, WorkspaceBuild, WriteInvocation,
            WriteMachine,
            clone_reading::{CloneReadFailure, HeadReading},
            crate_index_reading::{self, CrateIndexReadFailure},
            dart_reading::{DartReadFailure, DartReading},
            environment_reading::{MachineSearchPath, RegistryReadFailure, SearchPathReading},
            incoming_name,
            invocation::without_terminal_prompts,
            partial_download_path,
            release_reading::{ReleaseAsset, ReleaseReadFailure, ReleaseReading},
            superseded_name,
            workspace_reading::{Fingerprint, Revision, WorkspaceReadFailure, WorkspaceReading},
        },
        prerequisite::SignInStanding,
        reporting::{Advancing, Entry, RunReport, entry_of_this_task},
        version::Version,
    },
    anyhow::{Context, Result, anyhow, bail},
    futures::StreamExt,
    git2::{Cred, FetchOptions, RemoteCallbacks},
    reqwest::{Client, header},
    secrecy::ExposeSecret,
    std::{
        collections::{BTreeMap, BTreeSet},
        env,
        ffi::{OsStr, OsString},
        fs,
        io::Read,
        path::{Path, PathBuf},
        process::{Command as ProcessCommand, Stdio},
        sync::Arc,
        time::{Duration, Instant},
    },
    tokio::io::{AsyncBufReadExt, AsyncRead},
    url::Url,
};

pub mod clone;
pub mod dart;
pub mod elevation;
pub mod environment;
#[cfg(target_family = "windows")]
pub mod privileges;
pub mod workspace;

const NOTHING_PUBLISHED: u16 = 404;

pub struct LocalMachine<'report, 'access> {
    home_directory: PathBuf,
    tool_directory: PathBuf,
    download_directory: PathBuf,
    cargo_binaries_directory: PathBuf,
    github: &'access GitHubAccess,
    http_client: Client,
    report: &'report RunReport,
    elevated: bool,
}

impl<'report, 'access> LocalMachine<'report, 'access> {
    pub fn new(
        report: &'report RunReport,
        github: &'access GitHubAccess,
        tool_directory: PathBuf,
    ) -> Result<Self> {
        let home_directory =
            env::home_dir().ok_or_else(|| anyhow!("Could not find the home directory"))?;

        Ok(Self {
            download_directory: dirs::download_dir()
                .ok_or_else(|| anyhow!("Could not find the download directory"))?,
            cargo_binaries_directory: cargo_binaries_directory(&home_directory),
            home_directory,
            tool_directory,
            github,
            http_client: Client::default(),
            report,
            elevated: this_process_is_elevated()?,
        })
    }

    #[cfg(target_family = "windows")]
    pub fn note_the_privileges_it_holds(&self) {
        for line in privileges::opening_lines(self.elevated, &privileges::developer_mode_is_on()) {
            self.report.note(&line);
        }
    }

    async fn run(
        &self,
        tool: Tool,
        arguments: &[String],
        environment: &[(String, String)],
    ) -> Result<CommandOutput> {
        stream(
            Path::new(tool.program()),
            arguments,
            environment,
            None,
            self.report,
        )
        .await
    }

    async fn download(&self, url: &Url, destination: &Path) -> Result<()> {
        if let Some(parent_directory) = destination.parent() {
            fs::create_dir_all(parent_directory)?;
        }

        let partial_path = partial_download_path(destination);
        let _ = fs::remove_file(&partial_path);

        let response = self
            .http_client
            .get(url.as_str())
            .send()
            .await
            .with_context(|| format!("Could not start downloading {url}"))?;

        if !response.status().is_success() {
            bail!("Downloading {url} failed with status {}", response.status());
        }

        let total_bytes = response
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok())
            .and_then(|length| length.parse::<u64>().ok());

        let name = destination
            .file_name()
            .unwrap_or(destination.as_os_str())
            .to_string_lossy()
            .into_owned();
        let progress = self.report.advancing("downloading", &name, total_bytes);

        let mut partial_file = tokio::fs::File::create(&partial_path)
            .await
            .with_context(|| format!("Could not create {}", partial_path.display()))?;
        let mut body = response.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            progress.inc(chunk.len() as u64);
            tokio::io::copy(&mut chunk.as_ref(), &mut partial_file).await?;
        }
        drop(partial_file);
        progress.finish(format!("downloaded {name}"));

        fs::rename(&partial_path, destination).with_context(|| {
            format!(
                "Could not move {} into place at {}",
                partial_path.display(),
                destination.display()
            )
        })
    }

    async fn run_installer(&self, installer_path: &Path) -> Result<Placement> {
        match run_installer_at(installer_path, self.report).await {
            Ok(()) => Ok(Placement::Placed),
            Err(error) => {
                let Some(os_error) = refused_for_want_of(&error, Want::Elevation) else {
                    return Err(error);
                };
                let digest = fs::File::open(installer_path)
                    .and_then(ContentDigest::of)
                    .with_context(|| format!("Could not read {}", installer_path.display()))?;
                Ok(Placement::Refused(PrivilegeRefusal {
                    work: ElevatedWork::Installer {
                        installer_path: installer_path.to_path_buf(),
                        digest,
                    },
                    os_error,
                }))
            }
        }
    }

    fn git(&self, clone_directory: &Path, arguments: &[&str]) -> Result<()> {
        let arguments: Vec<String> = ["-C".to_owned(), clone_directory.display().to_string()]
            .into_iter()
            .chain(arguments.iter().map(|argument| (*argument).to_owned()))
            .collect();
        let output = capture(Path::new(Tool::Git.program()), &arguments, self.report)?;

        match output.exited.succeeded() {
            true => Ok(()),
            false => Err(refused(Tool::Git, &arguments, &output)),
        }
    }

    fn fetch_options<'token>(
        &'token self,
        token: &'token secrecy::SecretString,
        account: &'token str,
        progress: &'token Advancing<'_>,
        depth: FetchDepth,
    ) -> FetchOptions<'token> {
        let mut callbacks = signed_in_as(account, token);
        callbacks.transfer_progress(move |transfer| {
            progress.set_length(transfer.total_objects() as u64);
            progress.set_position(transfer.received_objects() as u64);
            true
        });

        let mut fetch_options = FetchOptions::new();
        fetch_options.remote_callbacks(callbacks);
        fetch_options.depth(depth.as_git_depth());
        fetch_options
    }
}

fn signed_in_as<'token>(
    account: &'token str,
    token: &'token secrecy::SecretString,
) -> RemoteCallbacks<'token> {
    let mut callbacks = RemoteCallbacks::new();
    callbacks.credentials(move |_url, username_from_url, _allowed| {
        Cred::userpass_plaintext(username_from_url.unwrap_or(account), token.expose_secret())
    });
    callbacks
}

#[derive(Debug, Clone, Copy)]
enum FetchDepth {
    WholeHistory,
    Commits(CloneDepth),
    DeepenedToWholeHistory,
}

impl FetchDepth {
    const GIT_WHOLE_HISTORY: i32 = 0;
    const GIT_UNSHALLOW: i32 = i32::MAX;

    fn as_git_depth(self) -> i32 {
        match self {
            FetchDepth::WholeHistory => Self::GIT_WHOLE_HISTORY,
            FetchDepth::Commits(depth) => {
                i32::try_from(depth.commits().get()).unwrap_or(Self::GIT_UNSHALLOW)
            }
            FetchDepth::DeepenedToWholeHistory => Self::GIT_UNSHALLOW,
        }
    }
}

impl From<Option<CloneDepth>> for FetchDepth {
    fn from(depth: Option<CloneDepth>) -> Self {
        match depth {
            None => FetchDepth::WholeHistory,
            Some(depth) => FetchDepth::Commits(depth),
        }
    }
}

fn builds_of_other_revisions_reaped(
    build_cache: &Path,
    keeping: &BTreeSet<PathBuf>,
) -> std::io::Result<Vec<(PathBuf, std::io::Result<()>)>> {
    let entries = match fs::read_dir(build_cache) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let held: Vec<PathBuf> = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;

    Ok(held
        .into_iter()
        .filter(|path| !keeping.contains(path))
        .map(|path| {
            let removed = fs::remove_dir_all(&path);
            (path, removed)
        })
        .collect())
}

fn rendered_invocation(program: &Path, arguments: &[String]) -> String {
    match arguments.is_empty() {
        true => program.display().to_string(),
        false => format!("{} {}", program.display(), arguments.join(" ")),
    }
}

fn capture(
    program: &Path,
    arguments: &[String],
    report: &RunReport,
) -> Result<CommandOutput, ProgramStartFailure> {
    capture_with(program, arguments, &[], report)
}

fn capture_with(
    program: &Path,
    arguments: &[String],
    environment: &[(String, String)],
    report: &RunReport,
) -> Result<CommandOutput, ProgramStartFailure> {
    report.note(&rendered_invocation(program, arguments));

    let output = ProcessCommand::new(launchable(program, environment))
        .args(arguments)
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| ProgramStartFailure::of(program, error))?;

    let standard_output = decode_output(&output.stdout);
    let standard_error = decode_output(&output.stderr);
    report.captured_output(&standard_output);
    report.captured_output(&standard_error);
    let exited = Exited::from(output.status);
    report.note(&format!("{} {exited}", program.display()));

    Ok(CommandOutput {
        exited,
        standard_output,
        standard_error,
    })
}

const UNTIL_IT_EXITS: Duration = Duration::from_millis(10);

fn capture_within(
    program: &Path,
    arguments: &[String],
    deadline: Duration,
    report: &RunReport,
) -> Result<CommandOutput, VersionReportFailure> {
    report.note(&rendered_invocation(program, arguments));
    let not_started = |error: std::io::Error| {
        VersionReportFailure::NotStarted(ProgramStartFailure::of(program, error))
    };

    let mut child = ProcessCommand::new(launchable(program, &[]))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(not_started)?;
    let piped_output = drained_aside(child.stdout.take());
    let piped_error = drained_aside(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(not_started)? {
            break status;
        }
        if started.elapsed() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let unfinished = VersionReportFailure::Unfinished {
                program: program.to_path_buf(),
                waited: deadline,
            };
            report.note(&unfinished.to_string());
            return Err(unfinished);
        }
        std::thread::sleep(UNTIL_IT_EXITS);
    };

    let standard_output = decode_output(&piped_output.join().unwrap_or_default());
    let standard_error = decode_output(&piped_error.join().unwrap_or_default());
    report.captured_output(&standard_output);
    report.captured_output(&standard_error);
    let exited = Exited::from(status);
    report.note(&format!("{} {exited}", program.display()));

    Ok(CommandOutput {
        exited,
        standard_output,
        standard_error,
    })
}

fn drained_aside(source: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut collected = Vec::new();
        if let Some(mut source) = source {
            let _ = source.read_to_end(&mut collected);
        }
        collected
    })
}

// ADR 0013
async fn stream(
    program: &Path,
    arguments: &[String],
    environment: &[(String, String)],
    working_directory: Option<&Path>,
    report: &RunReport,
) -> Result<CommandOutput> {
    let speaking_for = entry_of_this_task();
    report.child_line(
        speaking_for.as_ref(),
        &rendered_invocation(program, arguments),
    );

    let mut command = tokio::process::Command::new(launchable(program, environment));
    if let Some(directory) = working_directory {
        command.current_dir(directory);
    }
    let mut child = command
        .args(arguments)
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not run {}", program.display()))?;

    let piped_output = child.stdout.take().ok_or_else(|| {
        anyhow!(
            "{} gave nothing to read on standard output",
            program.display()
        )
    })?;
    let piped_error = child.stderr.take().ok_or_else(|| {
        anyhow!(
            "{} gave nothing to read on standard error",
            program.display()
        )
    })?;

    let (standard_output, standard_error) = tokio::join!(
        drain(piped_output, report, speaking_for.as_ref()),
        drain(piped_error, report, speaking_for.as_ref())
    );

    let status = child
        .wait()
        .await
        .with_context(|| format!("Could not wait for {}", program.display()))?;
    let exited = Exited::from(status);
    report.child_line(
        speaking_for.as_ref(),
        &format!("{} {exited}", program.display()),
    );

    Ok(CommandOutput {
        exited,
        standard_output,
        standard_error,
    })
}

async fn drain(
    source: impl AsyncRead + Unpin,
    report: &RunReport,
    speaking_for: Option<&Entry>,
) -> String {
    let mut reader = tokio::io::BufReader::new(source);
    let mut collected = String::new();
    let mut raw_line = Vec::new();

    loop {
        raw_line.clear();
        match reader.read_until(b'\n', &mut raw_line).await {
            Ok(0) => return collected,
            Err(error) => {
                report.note(&format!("stopped reading this child's output: {error}"));
                return collected;
            }
            Ok(_) => {}
        }

        let line = decode_output(&raw_line);
        report.child_line(speaking_for, line.trim_end_matches(['\r', '\n']));
        collected.push_str(&line);
    }
}

// ADR 0036
fn decode_output(bytes: &[u8]) -> String {
    let decoded = String::from_utf8_lossy(bytes);
    match decoded.contains('\0') {
        true => decoded.replace('\0', ""),
        false => decoded.into_owned(),
    }
}

fn displace(destination: &Path) -> Result<PathBuf> {
    let superseded = superseded_name(destination);
    let _ = fs::remove_file(&superseded);
    fs::rename(destination, &superseded)?;

    Ok(superseded)
}

fn swapped_in(
    destination: &Path,
    write_the_replacement: impl FnOnce(&Path) -> Result<()>,
) -> Result<Placement> {
    let incoming = incoming_name(destination);
    if let Err(unwritten) = write_the_replacement(&incoming) {
        let _ = fs::remove_file(&incoming);
        return Err(unwritten);
    }
    let moved_onto_the_name = || {
        format!(
            "Could not move {} onto {}",
            incoming.display(),
            destination.display()
        )
    };
    if destination.symlink_metadata().is_err() {
        return fs::rename(&incoming, destination)
            .map(|()| Placement::Placed)
            .with_context(moved_onto_the_name)
            .inspect_err(|_| {
                let _ = fs::remove_file(&incoming);
            });
    }

    let Ok(superseded) = displace(destination) else {
        let _ = fs::remove_file(&incoming);
        return Ok(Placement::Held(HeldReason::BeingExecuted(
            destination.to_path_buf(),
        )));
    };
    fs::rename(&incoming, destination)
        .map(|()| Placement::Placed)
        .with_context(moved_onto_the_name)
        .map_err(|failure| restoring(&superseded, destination, failure))
}

fn removed_or_displaced(path: &Path) -> Result<Option<PathBuf>> {
    let refused = match fs::remove_file(path) {
        Ok(()) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(refused) => refused,
    };

    displace(path)
        .map(Some)
        .with_context(|| format!("Could not remove {}: {refused}", path.display()))
}

#[derive(Debug, Default)]
struct KeptAside {
    moved: Vec<(PathBuf, PathBuf)>,
    placeholders: Vec<PathBuf>,
}

impl KeptAside {
    fn put_back(self) -> Result<()> {
        for placeholder in &self.placeholders {
            let _ = fs::remove_file(placeholder);
        }
        for (aside, file) in &self.moved {
            fs::rename(aside, file).with_context(|| {
                format!(
                    "Could not move {} back onto {}",
                    aside.display(),
                    file.display()
                )
            })?;
        }
        Ok(())
    }

    fn discard(self) {
        let _ = self.put_back();
    }
}

// 2026-10-05: `cargo uninstall` refuses a record naming a binary whose file is gone with
// "error: corrupt metadata, `<path>` does not exist when it should" on its standard error,
// exiting 101, and removes nothing; an empty file written at that path lets it through. cargo
// 1.99.0 on Windows 11.
// 2026-11-25: Windows refuses to delete the image of a running process but lets it be renamed,
// so each binary is moved aside rather than copied, and the uninstall deletes a placeholder.
// Windows 11.
fn kept_aside(files: &[PathBuf]) -> Result<KeptAside> {
    let mut kept = KeptAside::default();
    for file in files {
        let held = match file.symlink_metadata() {
            Ok(_) => {
                let aside = incoming_name(file);
                fs::rename(file, &aside)
                    .map(|()| kept.moved.push((aside, file.clone())))
                    .with_context(|| format!("Could not move {} aside", file.display()))
            }
            Err(_) => Ok(()),
        }
        .and_then(|()| {
            fs::write(file, [])
                .map(|()| kept.placeholders.push(file.clone()))
                .with_context(|| format!("Could not write a placeholder at {}", file.display()))
        });
        if let Err(failure) = held {
            kept.discard();
            return Err(failure);
        }
    }
    Ok(kept)
}

fn placed_from(staged: &Path, destination_directory: &Path) -> Result<Placement> {
    let mut built: Vec<PathBuf> = fs::read_dir(staged)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        })
        .with_context(|| format!("Could not read what cargo built into {}", staged.display()))?;
    built.sort();
    if built.is_empty() {
        bail!("cargo built no binary into {}", staged.display());
    }
    fs::create_dir_all(destination_directory)
        .with_context(|| format!("Could not create {}", destination_directory.display()))?;

    let mut placement = Placement::Placed;
    for binary in built {
        let destination = destination_directory.join(binary.file_name().unwrap_or_default());
        let swapped = swapped_in(&destination, |incoming| {
            fs::copy(&binary, incoming)
                .map(|_| ())
                .with_context(|| format!("Could not copy {}", binary.display()))
        })?;
        match swapped {
            Placement::Placed => {
                let _ = fs::remove_file(superseded_name(&destination));
            }
            held => placement = held,
        }
    }
    Ok(placement)
}

fn holds_the_same_bytes(source: &Path, destination: &Path) -> Result<bool> {
    let wanted =
        fs::read(source).with_context(|| format!("Could not read {}", source.display()))?;
    let held = fs::read(destination)
        .with_context(|| format!("Could not read {}", destination.display()))?;

    Ok(wanted == held)
}

fn restore(superseded: &Path, destination: &Path) -> Result<()> {
    fs::rename(superseded, destination).with_context(|| {
        format!(
            "Could not put {} back at {}",
            superseded.display(),
            destination.display()
        )
    })
}

fn restoring(superseded: &Path, destination: &Path, failure: anyhow::Error) -> anyhow::Error {
    match restore(superseded, destination) {
        Ok(()) => failure,
        Err(unrestored) => failure.context(format!("{unrestored:#}")),
    }
}

fn refused(tool: Tool, arguments: &[String], output: &CommandOutput) -> anyhow::Error {
    anyhow!(
        "{tool} {} failed, {}:\n{}\n{}",
        arguments.join(" "),
        output.exited,
        output.standard_output.trim(),
        output.standard_error.trim()
    )
}

async fn run_installer_at(installer_path: &Path, report: &RunReport) -> Result<()> {
    let output = stream(installer_path, &[], &[], None, report).await?;

    match output.exited.succeeded() {
        true => Ok(()),
        false => bail!(
            "{} failed, {}:\n{}\n{}",
            installer_path.display(),
            output.exited,
            output.standard_output.trim(),
            output.standard_error.trim()
        ),
    }
}

fn place_link(link_path: &Path, target_path: &Path) -> Result<()> {
    if let Some(parent_directory) = link_path.parent() {
        fs::create_dir_all(parent_directory).with_context(|| {
            format!(
                "Could not create the directory holding {}",
                link_path.display()
            )
        })?;
    }

    replace_existing_link(link_path)?;

    create_link(link_path, target_path).with_context(|| {
        format!(
            "Could not link {} to {}",
            link_path.display(),
            target_path.display()
        )
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Privilege,
    Elevation,
}

#[cfg(target_family = "windows")]
fn refused_for_want_of(error: &anyhow::Error, want: Want) -> Option<OsError> {
    use windows_sys::Win32::Foundation::{ERROR_ELEVATION_REQUIRED, ERROR_PRIVILEGE_NOT_HELD};

    let refusal = OsError(
        match want {
            Want::Privilege => ERROR_PRIVILEGE_NOT_HELD,
            Want::Elevation => ERROR_ELEVATION_REQUIRED,
        }
        .cast_signed(),
    );
    error
        .chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|cause| cause.raw_os_error() == Some(refusal.0))
        .then_some(refusal)
}

#[cfg(target_family = "unix")]
fn refused_for_want_of(_error: &anyhow::Error, _want: Want) -> Option<OsError> {
    None
}

#[cfg(target_family = "windows")]
fn this_process_is_elevated() -> Result<bool> {
    privileges::this_process_is_elevated()
}

#[cfg(target_family = "unix")]
fn this_process_is_elevated() -> Result<bool> {
    Ok(false)
}

fn cargo_binaries_directory(home_directory: &Path) -> PathBuf {
    match env::var_os("CARGO_HOME") {
        Some(cargo_home) => PathBuf::from(cargo_home).join("bin"),
        None => home_directory.join(".cargo").join("bin"),
    }
}

fn superseded_images_in(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };

    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().ends_with(SUPERSEDED_SUFFIX) && path.is_file())
        .collect()
}

fn executable_extensions(pathext: Option<&OsStr>) -> Vec<String> {
    let Some(pathext) = pathext else {
        return vec![String::new()];
    };

    std::iter::once(String::new())
        .chain(pathext.to_string_lossy().split(';').map(str::to_lowercase))
        .collect()
}

fn read_text_file(path: &Path) -> Result<Option<String>, FileReadFailure> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(FileReadFailure::of(path, error)),
    }
}

fn program_is_on_path(program: &str) -> bool {
    let extensions = executable_extensions(env::var_os("PATHEXT").as_deref());
    resolved_on(program, env::var_os("PATH").as_deref(), &extensions).is_some()
}

fn resolved_on(
    program: &str,
    search_path: Option<&OsStr>,
    extensions: &[String],
) -> Option<PathBuf> {
    env::split_paths(search_path?).find_map(|directory| {
        extensions
            .iter()
            .map(|extension| directory.join(format!("{program}{extension}")))
            .find(|candidate| candidate.is_file())
    })
}

fn launchable(program: &Path, environment: &[(String, String)]) -> PathBuf {
    let is_a_bare_name = program.parent() == Some(Path::new(""));
    if !is_a_bare_name {
        return program.to_path_buf();
    }

    let search_path = environment
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
        .map(|(_, value)| OsString::from(value))
        .or_else(|| env::var_os("PATH"));
    let extensions = launchable_extensions(env::var_os("PATHEXT").as_deref());
    resolved_on(
        &program.to_string_lossy(),
        search_path.as_deref(),
        &extensions,
    )
    .unwrap_or_else(|| program.to_path_buf())
}

fn launchable_extensions(pathext: Option<&OsStr>) -> Vec<String> {
    let extensions = executable_extensions(pathext);
    match pathext {
        None => extensions,
        Some(_) => extensions
            .into_iter()
            .filter(|extension| !extension.is_empty())
            .collect(),
    }
}

impl ReadMachine for LocalMachine<'_, '_> {
    fn home_directory(&self) -> &Path {
        &self.home_directory
    }

    fn tool_directory(&self) -> &Path {
        &self.tool_directory
    }

    fn superseded_images(&self) -> Vec<PathBuf> {
        let mut images: Vec<PathBuf> = self
            .displacement_directories()
            .iter()
            .flat_map(|directory| superseded_images_in(directory))
            .collect();
        images.sort();

        images
    }

    fn displacement_directories(&self) -> Vec<PathBuf> {
        vec![
            self.cargo_binaries_directory.clone(),
            self.binaries_directory(),
        ]
    }

    fn path_exists(&self, path: &Path) -> bool {
        path.symlink_metadata().is_ok()
    }

    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        fs::read_link(path).ok()
    }

    fn directory_entries(&self, directory: &Path) -> Result<Vec<PathBuf>, FileReadFailure> {
        fs::read_dir(directory)
            .and_then(|entries| {
                entries
                    .map(|entry| entry.map(|entry| entry.path()))
                    .collect()
            })
            .map_err(|error| FileReadFailure::of(directory, error))
    }

    fn canonical_path(&self, path: &Path) -> Option<PathBuf> {
        path.canonicalize().ok()
    }

    fn text_file_at(&self, path: &Path) -> Result<Option<String>, FileReadFailure> {
        read_text_file(path)
    }

    fn tool_is_present(&self, tool: Tool) -> bool {
        program_is_on_path(tool.program())
    }

    fn is_elevated(&self) -> bool {
        self.elevated
    }

    fn read(&self, invocation: &ReadInvocation) -> Result<CommandOutput, ProgramStartFailure> {
        capture(
            Path::new(invocation.tool().program()),
            &invocation.arguments(),
            self.report,
        )
    }

    fn read_cargo_workspace(
        &self,
        repository_path: &Path,
    ) -> Result<Option<WorkspaceReading>, WorkspaceReadFailure> {
        workspace::read(repository_path)
    }

    fn read_cargo_workspace_at(
        &self,
        repository_path: &Path,
        revision: &Revision,
    ) -> Result<BTreeMap<CrateName, Fingerprint>, WorkspaceReadFailure> {
        workspace::read_at(repository_path, revision)
    }

    fn resolve_commit(
        &self,
        repository_path: &Path,
        revision: &Revision,
    ) -> Result<(), WorkspaceReadFailure> {
        workspace::resolve_commit(repository_path, revision)
    }

    fn cargo_binaries_directory(&self) -> PathBuf {
        self.cargo_binaries_directory.clone()
    }

    fn check_presence(&self, check: &PresenceCheck) -> Result<Option<Answer>, ProgramStartFailure> {
        match check {
            PresenceCheck::PathExists { paths } => Ok(paths
                .first_found(|candidate| self.path_exists(&self.resolve_against_home(candidate)))),
            PresenceCheck::CommandOnPath { command } => {
                Ok(program_is_on_path(command).then_some(Answer::TheCheckItself))
            }
            PresenceCheck::CommandOutputContains {
                shell,
                args,
                contains,
            } => {
                let (program, arguments) = shell_invocation(*shell, args);
                let output = capture(Path::new(&program), &arguments, self.report)?;
                Ok(output
                    .standard_output
                    .contains(contains)
                    .then_some(Answer::TheCheckItself))
            }
        }
    }

    fn clone_is_shallow(&self, clone_directory: &Path) -> Result<bool, CloneReadFailure> {
        clone::is_shallow(clone_directory)
    }

    // ADR 0059
    fn read_clone_head(
        &self,
        clone_directory: &Path,
        branch: &GitReferenceName,
        account: &GitHubAccount,
    ) -> Result<HeadReading, CloneReadFailure> {
        let authenticated = self
            .github
            .account(account)
            .map_err(|failure| CloneReadFailure::AccountUnavailable(Arc::new(failure)))?;
        clone::read_head(
            clone_directory,
            branch,
            signed_in_as(account.as_ref(), authenticated.token().secret()),
        )
    }

    async fn latest_release(
        &self,
        repository: &GitHubRepository,
        account: Option<&GitHubAccount>,
    ) -> Result<Option<ReleaseReading>, ReleaseReadFailure> {
        let Some(account) = account else {
            return self.latest_release_anonymously(repository).await;
        };
        let authenticated = self
            .github
            .account(account)
            .map_err(|failure| ReleaseReadFailure::AccountUnavailable(Arc::new(failure)))?;
        latest_release_through(authenticated.client(), repository).await
    }

    async fn latest_release_anonymously(
        &self,
        repository: &GitHubRepository,
    ) -> Result<Option<ReleaseReading>, ReleaseReadFailure> {
        let client =
            octocrab::Octocrab::builder()
                .build()
                .map_err(|error| ReleaseReadFailure::Unasked {
                    repository: repository.clone(),
                    error: Arc::new(error),
                })?;
        latest_release_through(&client, repository).await
    }

    fn sign_in_standing(
        &self,
        gh: &Path,
        account: &estates::Account,
    ) -> Result<SignInStanding, estates::TokenRefused> {
        Ok(match gh_at(gh).assess(account)? {
            estates::Assessment::Held(_) => SignInStanding::Held,
            estates::Assessment::Expired => SignInStanding::Expired,
            estates::Assessment::Absent => SignInStanding::Absent,
        })
    }

    fn signed_in_reach(
        &self,
        gh: &Path,
        account: &estates::Account,
    ) -> Result<Option<estates::Reached<estates::Read>>, estates::TokenRefused> {
        Ok(match gh_at(gh).assess(account)? {
            estates::Assessment::Held(reached) => Some(reached),
            estates::Assessment::Expired | estates::Assessment::Absent => None,
        })
    }

    fn reading_client(
        &self,
        gh: &Path,
        reached: &estates::Reached<estates::Read>,
    ) -> Result<std::sync::Arc<octocrab::Octocrab>, String> {
        client_reading(gh, reached)
    }

    fn held_logins(&self, gh: &Path) -> Result<Vec<estates::Account>, estates::HeldUnread> {
        gh_at(gh).held_logins()
    }

    async fn source_head_commit(
        &self,
        gh: &Path,
        repository: &GitHubRepository,
        reached: &estates::Reached<estates::Read>,
    ) -> Result<crate::configuration::GitCommit, crate::machine::HeadUnread> {
        let client = client_reading(gh, reached).map_err(crate::machine::HeadUnread::Unasked)?;
        crate::github::head_commit(repository, &client)
            .await
            .map_err(|failure| match &failure {
                crate::configuration_source::EnvironmentFailure::GitHubFetch {
                    failure: fetched,
                    ..
                } => crate::github::head_unread_of(fetched),
                _ => crate::machine::HeadUnread::Unasked(failure.to_string()),
            })
    }

    async fn newest_published_crate(
        &self,
        crate_name: &CrateName,
    ) -> Result<CrateVersion, CrateIndexReadFailure> {
        let address = format!(
            "{}/{}",
            crate_index_reading::SPARSE_INDEX,
            crate_index_reading::index_file_of(crate_name)
        );
        let response = self
            .http_client
            .get(&address)
            .send()
            .await
            .map_err(|error| CrateIndexReadFailure::Unasked {
                crate_name: crate_name.clone(),
                error: Arc::new(error),
            })?;
        let status = response.status();
        if status.as_u16() == NOTHING_PUBLISHED {
            return Err(CrateIndexReadFailure::NoCrateNamed {
                crate_name: crate_name.clone(),
            });
        }
        if !status.is_success() {
            return Err(CrateIndexReadFailure::Refused {
                crate_name: crate_name.clone(),
                status,
            });
        }

        let index_file =
            response
                .text()
                .await
                .map_err(|error| CrateIndexReadFailure::ListingUnread {
                    crate_name: crate_name.clone(),
                    error: Arc::new(error),
                })?;
        crate_index_reading::newest_listed(crate_name, &index_file)
    }

    fn report_version(
        &self,
        binary_path: &Path,
        arguments: &[String],
    ) -> Result<CommandOutput, VersionReportFailure> {
        capture_within(binary_path, arguments, VERSION_REPORT_DEADLINE, self.report)
    }

    fn read_search_path(&self) -> Result<SearchPathReading, RegistryReadFailure> {
        environment::read_search_path()
    }

    fn read_machine_search_path(&self) -> Result<MachineSearchPath, RegistryReadFailure> {
        environment::read_machine_search_path()
    }

    fn read_environment_variable(
        &self,
        name: &VariableName,
    ) -> Result<Option<VariableValue>, RegistryReadFailure> {
        environment::read_variable(name)
    }

    fn read_dart_package(&self, package: &DartPackage) -> Result<DartReading, DartReadFailure> {
        dart::read(&self.dart_locations(), package, &|directory, arguments| {
            let arguments: Vec<String> = ["-C".to_owned(), directory.display().to_string()]
                .into_iter()
                .chain(arguments.iter().map(|argument| (*argument).to_owned()))
                .collect();
            capture_with(
                Path::new(Tool::Git.program()),
                &arguments,
                &without_terminal_prompts(),
                self.report,
            )
        })
    }
}

impl WriteMachine for LocalMachine<'_, '_> {
    fn create_link(&self, link_path: &Path, target_path: &Path) -> Result<Placement> {
        match place_link(link_path, target_path) {
            Ok(()) => Ok(Placement::Placed),
            Err(error) => match refused_for_want_of(&error, Want::Privilege) {
                Some(os_error) => Ok(Placement::Refused(PrivilegeRefusal {
                    work: ElevatedWork::Link {
                        link_path: link_path.to_path_buf(),
                        target_path: target_path.to_path_buf(),
                    },
                    os_error,
                })),
                None => Err(error),
            },
        }
    }

    fn remove_link(&self, link_path: &Path) -> Result<()> {
        replace_existing_link(link_path)
    }

    fn remove_binary(&self, path: &Path) -> Result<()> {
        removed_or_displaced(path).map(|displaced| {
            if let Some(superseded) = displaced {
                self.report.note(&format!(
                    "displaced {} to {}",
                    path.display(),
                    superseded.display()
                ));
            }
        })
    }

    fn write_text_file(&self, path: &Path, contents: &str) -> Result<()> {
        if let Some(parent_directory) = path.parent() {
            fs::create_dir_all(parent_directory).with_context(|| {
                format!("Could not create the directory holding {}", path.display())
            })?;
        }

        fs::write(path, contents).with_context(|| format!("Could not write {}", path.display()))
    }

    async fn clone_repository(
        &self,
        clone: &RepositoryClone,
        clone_directory: &Path,
        account: &GitHubAccount,
    ) -> Result<()> {
        let repository = &clone.repository;
        let authenticated = self.github.account(account)?;
        let owner = repository.owner.as_ref();
        let name = repository.repository.as_ref();
        let details = authenticated
            .client()
            .repos(owner, name)
            .get()
            .await
            .with_context(|| format!("Could not read the details of {repository}"))?;

        if let Some(parent_directory) = clone_directory.parent() {
            fs::create_dir_all(parent_directory)
                .with_context(|| format!("Could not create {}", parent_directory.display()))?;
        }
        let directory_path = clone_directory.to_path_buf();

        let url = details
            .html_url
            .ok_or_else(|| anyhow!("{repository} has no html url"))?;

        let progress = self.report.advancing("cloning", repository, None);
        let cloned = clone::make(
            url.as_str(),
            &directory_path,
            clone.branch.as_ref(),
            self.fetch_options(
                authenticated.token().secret(),
                account.as_ref(),
                &progress,
                FetchDepth::from(clone.depth),
            ),
        )
        .map_err(|error| {
            let _ = fs::remove_dir_all(&directory_path);
            anyhow!(error)
        })
        .with_context(|| format!("Could not clone {url} into {}", directory_path.display()));

        progress.finish(format!("cloned {repository}"));
        cloned
    }

    async fn deepen_clone(
        &self,
        repository: &GitHubRepository,
        clone_directory: &Path,
        account: &GitHubAccount,
    ) -> Result<()> {
        let authenticated = self.github.account(account)?;
        let clone = git2::Repository::open(clone_directory).with_context(|| {
            format!("Could not open the clone at {}", clone_directory.display())
        })?;
        let mut origin = clone
            .find_remote("origin")
            .with_context(|| format!("The clone at {} has no origin", clone_directory.display()))?;

        let progress = self.report.advancing("deepening", repository, None);
        let deepened = origin
            .fetch(
                &[] as &[&str],
                Some(&mut self.fetch_options(
                    authenticated.token().secret(),
                    account.as_ref(),
                    &progress,
                    FetchDepth::DeepenedToWholeHistory,
                )),
                None,
            )
            .with_context(|| {
                format!(
                    "Could not fetch the whole history of {repository} into {}",
                    clone_directory.display()
                )
            });

        progress.finish(format!("deepened {repository}"));
        deepened
    }

    // ADR 0059
    async fn follow_branch(
        &self,
        repository: &GitHubRepository,
        clone_directory: &Path,
        branch: &GitReferenceName,
        depth: Option<CloneDepth>,
        account: &GitHubAccount,
    ) -> Result<Placement> {
        let authenticated = self.github.account(account)?;

        clone::follow(clone_directory, branch, depth, |refspec, within| {
            let clone = git2::Repository::open(clone_directory)?;
            let mut origin = clone.find_remote("origin")?;
            let progress = self.report.advancing("fetching", repository, None);
            let fetched = origin
                .fetch(
                    &[refspec],
                    Some(&mut self.fetch_options(
                        authenticated.token().secret(),
                        account.as_ref(),
                        &progress,
                        FetchDepth::from(within),
                    )),
                    None,
                )
                .with_context(|| {
                    format!(
                        "Could not fetch {branch} of {repository} into {}",
                        clone_directory.display()
                    )
                });

            progress.finish(format!("fetched {branch} of {repository}"));
            fetched
        })
    }

    async fn download_installer(
        &self,
        installer: &Installer,
        release_asset: Option<&ReleaseAsset>,
    ) -> Result<Downloaded<Installer>> {
        let (url, file_name) = match (&installer.source, release_asset) {
            (
                ApplicationSource::Uri {
                    uri,
                    installer_file_name,
                },
                _,
            ) => (uri.clone(), installer_file_name.clone()),
            (ApplicationSource::GitHubRelease { .. }, Some(asset)) => {
                (asset.download_url.clone(), asset.name.clone())
            }
            (ApplicationSource::GitHubRelease { .. }, None) => bail!(
                "{} could not be installed: its release asset was not read",
                installer.name
            ),
        };

        let installer_path = self.download_directory.join(file_name);
        self.download(&url, &installer_path).await?;
        Ok(Downloaded::fetched(installer.clone(), installer_path))
    }

    async fn install_application(&self, downloaded: Downloaded<Installer>) -> Result<Placement> {
        self.run_installer(downloaded.file()).await
    }

    #[cfg(target_family = "windows")]
    async fn run_elevated(&self, batch: &ElevatedBatch<()>) -> Result<Elevation> {
        elevation::run_elevated(batch, self.report).await
    }

    #[cfg(target_family = "unix")]
    async fn run_elevated(&self, _batch: &ElevatedBatch<()>) -> Result<Elevation> {
        bail!("Elevation is asked for only on Windows")
    }

    async fn download_released_binary(
        &self,
        binary: &ReleasedBinary,
        asset: &ReleaseAsset,
    ) -> Result<Downloaded<ReleasedBinary>> {
        let archive_path = self.download_directory.join(&asset.name);
        self.download(&asset.download_url, &archive_path).await?;
        Ok(Downloaded::fetched(binary.clone(), archive_path))
    }

    fn sign_in_anyone(
        &self,
        gh: &Path,
        within: std::time::Duration,
    ) -> Result<estates::Reached<estates::Read>, estates::AnyoneRefused> {
        gh_at(gh).sign_in_anyone(within)
    }

    fn sign_in(
        &self,
        gh: &Path,
        account: &estates::Account,
        within: std::time::Duration,
    ) -> Result<estates::Reached<estates::Read>, estates::SignInRefused> {
        gh_at(gh).sign_in(account, within)
    }

    async fn install_gh(&self, asset: &ReleaseAsset, destination: &Path) -> Result<()> {
        let archive_path = self.download_directory.join(&asset.name);
        self.download(&asset.download_url, &archive_path).await?;
        let contents = gh_out_of(&archive_path)?;
        if let Some(directory) = destination.parent() {
            fs::create_dir_all(directory)
                .with_context(|| format!("Could not create {}", directory.display()))?;
        }
        placed_whole(destination, |incoming| {
            place_executable(incoming, &contents)
        })
    }

    fn install_released_binary(&self, downloaded: Downloaded<ReleasedBinary>) -> Result<Placement> {
        let binary = downloaded.declared();
        let contents = read_archive_entry(downloaded.file(), &binary.entry)?;
        let installed_path = binary.path_within(&self.binaries_directory());

        fs::create_dir_all(self.binaries_directory())
            .with_context(|| format!("Could not create {}", self.binaries_directory().display()))?;

        // ADR 0022
        let Err(refused) = place_executable(&installed_path, &contents) else {
            return Ok(Placement::Placed);
        };

        swapped_in(&installed_path, |incoming| {
            place_executable(incoming, &contents)
        })
        .with_context(|| {
            format!(
                "{} could not be written: {refused:#}",
                installed_path.display()
            )
        })
    }

    fn put_on_search_path(&self, directory: &Path) -> Result<()> {
        environment::put_on_search_path(directory)
    }

    #[cfg(target_family = "windows")]
    fn put_first_on_machine_search_path(&self, directory: &Path) -> Result<Placement> {
        environment::put_first_on_machine_search_path(directory)
    }

    fn set_environment_variable(&self, name: &VariableName, value: &VariableValue) -> Result<()> {
        environment::set_variable(name, value)
    }

    async fn write(&self, invocation: &WriteInvocation) -> Result<CommandOutput> {
        let arguments = invocation.arguments();
        let output = self
            .run(invocation.tool(), &arguments, &invocation.environment())
            .await?;
        match output.exited.succeeded() {
            true => Ok(output),
            false => Err(refused(invocation.tool(), &arguments, &output)),
        }
    }

    async fn attempt_write(&self, invocation: &WriteInvocation) -> Result<CommandOutput> {
        self.run(
            invocation.tool(),
            &invocation.arguments(),
            &invocation.environment(),
        )
        .await
    }

    async fn write_over_running_images(&self, invocation: &WriteInvocation) -> Result<Placement> {
        let arguments = invocation.arguments();
        let output = self.run(invocation.tool(), &arguments, &[]).await?;
        if output.exited.succeeded() {
            return Ok(Placement::Placed);
        }
        if let Some(reason) = invocation.held_by(&output) {
            return Ok(Placement::Held(reason));
        }

        let Some(copy) = invocation.refused_copy(&output) else {
            return Err(refused(invocation.tool(), &arguments, &output));
        };

        match holds_the_same_bytes(&copy.source, &copy.destination)? {
            true => {
                self.report.note(&format!(
                    "{} is running and already holds what would have been copied over it",
                    copy.destination.display()
                ));
                Ok(Placement::Placed)
            }
            false => Ok(Placement::Held(HeldReason::BeingExecuted(copy.destination))),
        }
    }

    async fn write_displacing(&self, invocation: &DisplacingInvocation) -> Result<Placement> {
        let tool = invocation.tool();
        let arguments = invocation.arguments();
        let environment = invocation.environment();

        let output = self.run(tool, &arguments, &environment).await?;
        if output.exited.succeeded() {
            return Ok(Placement::Placed);
        }

        let Some(destination) = invocation.refused_destination(&output) else {
            return Err(refused(tool, &arguments, &output));
        };

        let Ok(superseded) = displace(&destination) else {
            return Ok(Placement::Held(HeldReason::BeingExecuted(destination)));
        };
        self.report
            .note(&format!("displaced {}", destination.display()));

        match self.run(tool, &arguments, &environment).await {
            Ok(retried) if retried.exited.succeeded() => Ok(Placement::Placed),
            Ok(retried) => Err(restoring(
                &superseded,
                &destination,
                refused(tool, &arguments, &retried),
            )),
            Err(error) => Err(restoring(&superseded, &destination, error)),
        }
    }

    async fn install_workspace_member(&self, install: &MemberInstall) -> Result<Placement> {
        let build_cache = self.build_cache_directory();
        let staging = install.staging_directory(&build_cache);
        // 2026-11-10: `cargo install --no-track --root <staging>` writes only the built binaries,
        // into `<staging>\bin`, and records nothing; run again over them it refuses with "binary
        // `<name>.exe` already exists in destination" and exits 101. cargo 1.99.1 on Windows 11.
        if staging.exists() {
            fs::remove_dir_all(&staging)
                .with_context(|| format!("Could not clear {}", staging.display()))?;
        }

        let arguments = install.arguments(&build_cache);
        let built = self
            .run(Tool::Cargo, &arguments, &install.environment(&build_cache))
            .await
            .and_then(|output| match output.exited.succeeded() {
                true => placed_from(
                    &install.staged_binaries_directory(&build_cache),
                    &self.cargo_binaries_directory,
                ),
                false => Err(refused(Tool::Cargo, &arguments, &output)),
            });
        let _ = fs::remove_dir_all(&staging);
        built
    }

    async fn untrack_cargo_record(&self, untracking: &RecordUntracking) -> Result<()> {
        let files: Vec<PathBuf> = untracking
            .binary_files
            .iter()
            .map(|file| self.cargo_binaries_directory.join(file))
            .collect();
        let kept = kept_aside(&files)?;

        let arguments = untracking.arguments();
        match self
            .run(Tool::Cargo, &arguments, &untracking.environment())
            .await
        {
            Ok(output) if output.exited.succeeded() => kept.put_back(),
            Ok(output) => {
                kept.discard();
                Err(refused(Tool::Cargo, &arguments, &output))
            }
            Err(failure) => {
                kept.discard();
                Err(failure)
            }
        }
    }

    fn reap_builds_of_other_revisions(&self, building: &BTreeSet<Revision>) {
        let build_cache = self.build_cache_directory();
        let keeping: BTreeSet<PathBuf> = building
            .iter()
            .map(|revision| revision.build_directory_in(&build_cache))
            .collect();

        let reaped = match builds_of_other_revisions_reaped(&build_cache, &keeping) {
            Ok(reaped) => reaped,
            Err(error) => {
                self.report.note(&format!(
                    "could not read the build cache {}: {error}",
                    build_cache.display()
                ));
                return;
            }
        };
        for (directory, removed) in reaped {
            let directory = directory.display();
            self.report.note(&match removed {
                Ok(()) => format!("reaped the build directory {directory}"),
                Err(error) => format!("could not reap the build directory {directory}: {error}"),
            });
        }
    }

    async fn build_workspace_members(&self, build: &WorkspaceBuild<'_>) -> Result<()> {
        let build_cache = self.build_cache_directory();
        let source = build.source_directory(&build_cache);
        let clone_directory = build.clone_directory();
        let source_argument = source.display().to_string();

        if source.exists() {
            fs::remove_dir_all(&source)
                .with_context(|| format!("Could not clear {}", source.display()))?;
        }
        self.git(clone_directory, &["worktree", "prune"])?;
        self.git(
            clone_directory,
            &[
                "worktree",
                "add",
                "--detach",
                &source_argument,
                build.revision().as_ref(),
            ],
        )?;

        let arguments = build.arguments();
        let built = stream(
            Path::new(Tool::Cargo.program()),
            &arguments,
            &build.environment(&build_cache),
            Some(&source),
            self.report,
        )
        .await
        .and_then(|output| match output.exited.succeeded() {
            true => Ok(()),
            false => Err(refused(Tool::Cargo, &arguments, &output)),
        });
        let removed = self.git(
            clone_directory,
            &["worktree", "remove", "--force", &source_argument],
        );

        match (built, removed) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(failure), Ok(())) => Err(failure),
            (Ok(()), Err(unremoved)) => Err(unremoved),
            (Err(failure), Err(unremoved)) => Err(failure.context(format!("{unremoved:#}"))),
        }
    }

    async fn replace(&self, invocation: &ReplacingInvocation) -> Result<Replacement> {
        let tool = invocation.tool();
        let commands = invocation.commands();

        let the_name_was_freed = self
            .run(tool, &commands.free_the_name, &[])
            .await?
            .exited
            .succeeded();
        let claimed = self.run(tool, &commands.claim_the_name, &[]).await?;
        if claimed.exited.succeeded() {
            return Ok(Replacement::Replaced);
        }

        invocation.refused_claim(
            the_name_was_freed,
            refused(tool, &commands.claim_the_name, &claimed),
        )
    }

    fn sweep_superseded_images(&self) {
        for image in self.superseded_images() {
            if fs::remove_file(&image).is_ok() {
                self.report.note(&format!("removed {}", image.display()));
            }
        }
    }

    async fn run_declared_command(&self, shell: Shell, args: &[String]) -> Result<CommandOutput> {
        let (program, arguments) = shell_invocation(shell, args);
        stream(Path::new(&program), &arguments, &[], None, self.report).await
    }
}

impl WriteSource for LocalMachine<'_, '_> {
    fn rewrite(&self, migration: &Migration) -> Result<()> {
        fs::write(migration.path(), migration.contents())
            .with_context(|| format!("Could not rewrite {}", migration.path().display()))
    }
}

fn shell_invocation(shell: Shell, args: &[String]) -> (String, Vec<String>) {
    let command = args.join(" ");
    match shell {
        Shell::Bash => (
            Tool::Bash.program().to_owned(),
            vec!["-c".to_owned(), command],
        ),
        Shell::CommandPrompt => ("cmd".to_owned(), vec!["/C".to_owned(), command]),
        Shell::PowerShell => (
            Tool::PowerShell.program().to_owned(),
            vec!["-NoProfile".to_owned(), "-Command".to_owned(), command],
        ),
        Shell::Wsl => (
            Tool::Wsl.program().to_owned(),
            vec!["--".to_owned(), "bash".to_owned(), "-c".to_owned(), command],
        ),
    }
}

// ADR 0005
fn replace_existing_link(link_path: &Path) -> Result<()> {
    let Ok(metadata) = link_path.symlink_metadata() else {
        return Ok(());
    };

    if !metadata.file_type().is_symlink() {
        bail!(
            "{} already exists and is not a link. Move it aside to let the dotfiles repository \
             own it; this tool will not delete something it did not create.",
            link_path.display()
        );
    }

    match links_a_directory(&metadata) {
        true => fs::remove_dir(link_path),
        false => fs::remove_file(link_path),
    }
    .with_context(|| format!("Could not remove the link at {}", link_path.display()))
}

#[cfg(target_family = "windows")]
fn links_a_directory(link_metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::FileTypeExt;
    link_metadata.file_type().is_symlink_dir()
}

#[cfg(not(target_family = "windows"))]
fn links_a_directory(_link_metadata: &fs::Metadata) -> bool {
    false
}

async fn latest_release_through(
    client: &octocrab::Octocrab,
    repository: &GitHubRepository,
) -> Result<Option<ReleaseReading>, ReleaseReadFailure> {
    let owner = repository.owner.as_ref();
    let name = repository.repository.as_ref();
    let asked = client.repos(owner, name).releases().get_latest().await;

    let release = match asked {
        Ok(release) => release,
        Err(octocrab::Error::GitHub { source, .. })
            if source.status_code.as_u16() == NOTHING_PUBLISHED =>
        {
            return Ok(None);
        }
        Err(error) => {
            return Err(ReleaseReadFailure::Unasked {
                repository: repository.clone(),
                error: Arc::new(error),
            });
        }
    };

    let Ok(version) = Version::try_from(release.tag_name.as_str()) else {
        return Err(ReleaseReadFailure::TaggedAnUnreadableVersion {
            repository: repository.clone(),
            tag: release.tag_name,
        });
    };

    Ok(Some(ReleaseReading {
        version,
        assets: release
            .assets
            .into_iter()
            .map(|asset| ReleaseAsset {
                name: asset.name,
                download_url: asset.browser_download_url,
            })
            .collect(),
    }))
}

fn is_gh_entry(name: &str) -> bool {
    let name = name.replace('\\', "/");
    let mut components = name.rsplit('/').filter(|component| !component.is_empty());
    let (Some(file), Some(directory)) = (components.next(), components.next()) else {
        return false;
    };
    directory == "bin" && (file == "gh" || file == "gh.exe")
}

fn gh_out_of(archive_path: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(archive_path)
        .with_context(|| format!("Could not open {}", archive_path.display()))?;
    let unheld = || anyhow!("{} holds no bin/gh", archive_path.display());
    if archive_path.to_string_lossy().ends_with(".tar.gz") {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in archive
            .entries()
            .with_context(|| format!("Could not read {} as a tarball", archive_path.display()))?
        {
            let mut entry = entry?;
            if is_gh_entry(&entry.path()?.to_string_lossy()) {
                let mut contents = Vec::new();
                entry.read_to_end(&mut contents)?;
                return Ok(contents);
            }
        }
        return Err(unheld());
    }
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Could not read {} as a zip archive", archive_path.display()))?;
    let name = archive
        .file_names()
        .find(|name| is_gh_entry(name))
        .map(str::to_owned)
        .ok_or_else(unheld)?;
    let mut contents = Vec::new();
    archive.by_name(&name)?.read_to_end(&mut contents)?;
    Ok(contents)
}

fn read_archive_entry(archive_path: &Path, entry: &ArchiveEntry) -> Result<Vec<u8>> {
    let file = fs::File::open(archive_path)
        .with_context(|| format!("Could not open {}", archive_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Could not read {} as a zip archive", archive_path.display()))?;

    let held: Vec<String> = archive.file_names().map(str::to_owned).collect();
    let mut held_entry = archive.by_name(&entry.to_string()).map_err(|_| {
        anyhow!(
            "{} holds no entry {entry}. It holds {}",
            archive_path.display(),
            held.join(", ")
        )
    })?;

    let mut contents = Vec::new();
    held_entry
        .read_to_end(&mut contents)
        .with_context(|| format!("Could not read {entry} out of {}", archive_path.display()))?;
    Ok(contents)
}

fn placed_whole(
    destination: &Path,
    write_the_replacement: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    match swapped_in(destination, write_the_replacement)? {
        Placement::Placed => Ok(()),
        Placement::Held(reason) => Err(anyhow!(
            "{} could not be replaced: {reason}",
            destination.display()
        )),
        Placement::Refused(refusal) => Err(anyhow!(
            "{} could not be replaced: {refusal}",
            destination.display()
        )),
    }
}

fn place_executable(destination: &Path, contents: &[u8]) -> Result<()> {
    fs::write(destination, contents)
        .with_context(|| format!("Could not write {}", destination.display()))?;
    make_executable(destination)
}

#[cfg(target_family = "windows")]
fn make_executable(_destination: &Path) -> Result<()> {
    Ok(())
}

#[cfg(target_family = "unix")]
fn make_executable(destination: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(destination)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(destination, permissions)
        .with_context(|| format!("Could not make {} executable", destination.display()))
}

#[cfg(target_family = "windows")]
fn create_link(link_path: &Path, target_path: &Path) -> Result<()> {
    match target_path.is_dir() {
        true => std::os::windows::fs::symlink_dir(target_path, link_path),
        false => std::os::windows::fs::symlink_file(target_path, link_path),
    }
    .map_err(Into::into)
}

#[cfg(target_family = "unix")]
fn create_link(link_path: &Path, target_path: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target_path, link_path).map_err(Into::into)
}

const GH_SHARED_CONFIGURATION: &str = "GH_CONFIG_DIR";

fn client_reading(
    gh: &Path,
    reached: &estates::Reached<estates::Read>,
) -> Result<std::sync::Arc<octocrab::Octocrab>, String> {
    let token = gh_at(gh)
        .token(reached)
        .map_err(|refused| refused.to_string())?;
    octocrab::Octocrab::builder()
        .personal_token(token.secret().clone())
        .build()
        .map(std::sync::Arc::new)
        .map_err(|failure| failure.to_string())
}

fn gh_at(gh: &Path) -> estates::Gh {
    estates::Gh::at(gh.to_path_buf()).clearing(GH_SHARED_CONFIGURATION)
}

#[cfg(test)]
mod tests;
