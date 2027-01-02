use {
    crate::{
        configuration_source::WriteSource,
        machine::{
            CargoInstall, CommandLine, CommandOutput, ContentDigest, DartBundleInUse, DartInstall,
            DotnetToolUpdate, Downloaded, DownloadedFile, ElevatedBatch, ElevatedWork, Elevation,
            Exited, FailedExit, FileReadFailure, FvmCommand, MemberInstall, OsError,
            PackageCommand, Placement, PrivilegeRefusal, ProgramStartFailure, ReadInvocation,
            ReadMachine, RecordUntracking, SUPERSEDED_EXTENSION, Tool, UnmovedProgram,
            UnmovedPrograms, UvCommand, UvObstacle, VERSION_REPORT_DEADLINE, VersionReportFailure,
            WingetCommand, WingetObstacle, WorkspaceBuild, WriteMachine,
            build_cache::KeptBuilds,
            build_reading::{BuiltMember, WorkspaceBuilt},
            claude_mcp::{self, Removal},
            clone_fetching::{FetchFailureCause, FetchOutcome},
            clone_reading::CloneReadFailure,
            crate_index_reading::{self, CrateIndexReadFailure},
            dart_reading::{DartMirrors, DartReadFailure, DartReading},
            environment_reading::{
                MachineSearchPath, RegistryReadFailure, SearchPathReading, SetVariable,
            },
            incoming_name,
            package_commands::updating_winget_sources,
            placing::{RunningImages, failure_after},
            release_reading::{self, ReleaseAsset, ReleaseReadFailure, ReleaseReading},
            superseded_names,
            workspace_reading::{TrackedWorkspace, WorkspaceReadFailure},
        },
        prerequisite::gh_within,
        reporting::{ObjectsReceived, RunReport, entry_of_this_task},
    },
    anyhow::{Context, Result, anyhow, bail},
    cargo_workspace::Fingerprint,
    child_answer::{
        git_environment::{INJECTING_VARIABLES, REDIRECTING_VARIABLES},
        search_path::{executable_extensions, find_program},
    },
    clock::{Clock, Deadline, SystemClock},
    configuration::{
        Answer, ApplicationSource, ArchiveEntry, ClaudeMcpServer, CrateVersion, DartPackage,
        GitHubRepository, Installer, Migration, PackageName, PresenceCheck, ReleasedBinary,
        RepositoryClone, ShellCommand, VariableName, VariableValue,
    },
    estates::ReadAnswer,
    futures::StreamExt,
    git::{
        Allowance, CloneHistory, Credential, DeclaredClone, GitConfiguration, NewClone,
        TrackedBranch, UnreadToken,
    },
    git_names::Commit,
    git_reading::{Presence, Unreadable},
    platform::Platform,
    reqwest::{Client, header},
    std::{
        collections::{BTreeMap, BTreeSet},
        convert::Infallible,
        env,
        ffi::OsString,
        fs,
        io::Read,
        path::{Path, PathBuf},
        process::{Command as ProcessCommand, Stdio},
        sync::{Arc, Mutex, PoisonError},
        time::Duration,
    },
    tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt},
    url::Url,
};

pub mod clone;
pub mod dart;
pub mod elevation;
pub mod environment;
pub mod git;
pub mod member_build;
#[cfg(target_family = "windows")]
pub mod privileges;
#[cfg(target_family = "windows")]
mod wide;
pub mod workspace;

const SILENCE_ENDING_A_DOWNLOAD: Duration = Duration::from_secs(60);

fn client_giving_up_after(silence: Duration) -> Result<Client> {
    Client::builder()
        .read_timeout(silence)
        .build()
        .context("Could not make a client to download with")
}

pub struct LocalMachine<'report> {
    gh: estates::Gh,
    reading_clients: ReadingClients,
    home_directory: PathBuf,
    tool_directory: PathBuf,
    installers: Mutex<Vec<DownloadedFile>>,
    cargo_home: PathBuf,
    http_client: Client,
    report: &'report RunReport,
    elevated: bool,
}

impl<'report> LocalMachine<'report> {
    pub fn new(
        report: &'report RunReport,
        home_directory: PathBuf,
        tool_directory: PathBuf,
    ) -> Result<Self> {
        Ok(Self {
            gh: gh_at(&gh_within(&home_directory)),
            reading_clients: ReadingClients::default(),
            installers: Mutex::default(),
            cargo_home: cargo_home(env::var_os("CARGO_HOME"), &home_directory),
            home_directory,
            tool_directory,
            http_client: client_giving_up_after(SILENCE_ENDING_A_DOWNLOAD)?,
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

    async fn run(&self, command_line: &CommandLine) -> Result<CommandOutput> {
        stream_command_line(command_line, None, StandardOutput::Shown, self.report).await
    }

    async fn run_to_success(&self, command_line: &CommandLine) -> Result<()> {
        let output = self.run(command_line).await?;
        match output.exited.succeeded() {
            true => Ok(()),
            false => Err(output.failure_of(command_line)),
        }
    }

    async fn run_package_command<C: PackageCommand>(
        &self,
        command: &C,
    ) -> Result<Placement<C::Obstacle>> {
        let output = self.run(&command.command_line()).await?;
        command.placement(&output, |copy| {
            let identical = holds_the_same_bytes(&copy.source, &copy.destination)?;
            if identical {
                self.report.note(&format!(
                    "{} is running and already holds what would have been copied over it",
                    copy.destination.display()
                ));
            }
            Ok(identical)
        })
    }

    async fn download(&self, url: &Url, name: &str) -> Result<DownloadedFile> {
        let downloaded = DownloadedFile::in_a_folder_of_its_own(name)
            .with_context(|| format!("Could not create a temporary folder for {name}"))?;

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

        let progress = self.report.advancing("downloading", name, total_bytes);

        let mut file = tokio::fs::File::create(downloaded.path())
            .await
            .with_context(|| format!("Could not create {}", downloaded.path().display()))?;
        let mut body = response.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.with_context(|| format!("Could not finish downloading {url}"))?;
            progress.advance_by(chunk.len() as u64);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        progress.finish(format!("downloaded {name}"));

        Ok(downloaded)
    }

    async fn run_installer(&self, installer_path: &Path) -> Result<Placement<PrivilegeRefusal>> {
        placed_or_refused(run_installer_at(installer_path, self.report).await, || {
            let digest = fs::File::open(installer_path)
                .and_then(ContentDigest::of)
                .with_context(|| format!("Could not read {}", installer_path.display()))?;
            Ok(ElevatedWork::Installer {
                installer_path: installer_path.to_path_buf(),
                digest,
            })
        })
    }

    fn git_credential(
        &self,
        answer: &ReadAnswer,
    ) -> impl FnOnce() -> Result<Credential, UnreadToken> + Send + 'static {
        let gh = gh_within(&self.home_directory);
        let answer = answer.clone();
        move || Credential::of(&answer, |reached| gh_at(&gh).token(reached))
    }

    fn git_credential_before(
        &self,
        deadline: Deadline,
        answer: &ReadAnswer,
    ) -> impl FnOnce() -> Result<Credential, FetchFailureCause> + Send + 'static {
        let gh = gh_within(&self.home_directory);
        let answer = answer.clone();
        move || {
            Credential::handed_over_in_time(&answer, |reached| {
                gh_at(&gh).token_before(reached, deadline)
            })
        }
    }
}

async fn off_the_runtime<Output: Send + 'static>(
    work: impl FnOnce() -> Output + Send + 'static,
) -> Output {
    finished(tokio::task::spawn_blocking(work).await)
}

fn finished<Output>(joined: Result<Output, tokio::task::JoinError>) -> Output {
    joined.unwrap_or_else(|unfinished| std::panic::resume_unwind(unfinished.into_panic()))
}

fn builds_reaped(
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

fn child(program: &Path, arguments: &[String], environment: &[(String, String)]) -> ProcessCommand {
    let mut command = ProcessCommand::new(launchable(program, environment));
    for redirecting in REDIRECTING_VARIABLES {
        command.env_remove(redirecting);
    }
    if program == Path::new(Tool::Git.program()) {
        for injecting in INJECTING_VARIABLES {
            command.env_remove(injecting);
        }
    }
    hand_over(&mut command, program, arguments);
    command.envs(environment.iter().map(|(name, value)| (name, value)));
    command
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

    let output = child(program, arguments, environment)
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

#[derive(Debug, PartialEq, Eq)]
enum Awaited<Status> {
    Ended(Status),
    StillRunning,
    OutOfTime,
}

impl<Status> Awaited<Status> {
    fn after(elapsed: Duration, deadline: Duration, ended: Option<Status>) -> Self {
        match ended {
            Some(status) => Self::Ended(status),
            None if elapsed >= deadline => Self::OutOfTime,
            None => Self::StillRunning,
        }
    }
}

fn capture_within(
    program: &Path,
    arguments: &[String],
    deadline: Duration,
    clock: &impl Clock,
    report: &RunReport,
) -> Result<CommandOutput, VersionReportFailure> {
    report.note(&rendered_invocation(program, arguments));
    let not_started = |error: std::io::Error| {
        VersionReportFailure::NotStarted(ProgramStartFailure::of(program, error))
    };

    let mut child = child(program, arguments, &[])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(not_started)?;
    let piped_output = drained_aside(child.stdout.take());
    let piped_error = drained_aside(child.stderr.take());

    let started = clock.instant();
    let status = loop {
        let ended = child.try_wait().map_err(not_started)?;
        match Awaited::after(clock.elapsed(started), deadline, ended) {
            Awaited::Ended(status) => break status,
            Awaited::StillRunning => clock.sleep_blocking(UNTIL_IT_EXITS),
            Awaited::OutOfTime => {
                let _ = child.kill();
                let _ = child.wait();
                let unfinished = VersionReportFailure::Unfinished {
                    program: program.to_path_buf(),
                    waited: deadline,
                };
                report.note(&unfinished.to_string());
                return Err(unfinished);
            }
        }
    };

    let standard_output = read_aside(piped_output, program, report)?;
    let standard_error = read_aside(piped_error, program, report)?;
    report.captured_output(&standard_output);
    report.captured_output(&standard_error);
    let exited = Exited::from(status);
    report.note(&format!("{} {exited}", program.display()));

    if !exited.succeeded() {
        return Err(VersionReportFailure::Refused(FailedExit {
            exited,
            standard_error,
        }));
    }
    Ok(CommandOutput {
        exited,
        standard_output,
        standard_error,
    })
}

type Draining = std::thread::JoinHandle<std::io::Result<Vec<u8>>>;

fn drained_aside(source: Option<impl Read + Send + 'static>) -> Draining {
    std::thread::spawn(move || {
        let mut collected = Vec::new();
        if let Some(mut source) = source {
            source.read_to_end(&mut collected)?;
        }
        Ok(collected)
    })
}

fn read_aside(
    draining: Draining,
    program: &Path,
    report: &RunReport,
) -> Result<String, VersionReportFailure> {
    draining
        .join()
        .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked))
        .map(|printed| decode_output(&printed))
        .map_err(|error| {
            let unread = VersionReportFailure::OutputUnread {
                program: program.to_path_buf(),
                error: Arc::new(error),
            };
            report.note(&unread.to_string());
            unread
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StandardOutput {
    Shown,
    ReadByTheCaller,
}

async fn stream_command_line(
    command_line: &CommandLine,
    working_directory: Option<&Path>,
    standard_output: StandardOutput,
    report: &RunReport,
) -> Result<CommandOutput> {
    stream(
        Path::new(command_line.program),
        &command_line.arguments,
        &command_line.environment,
        working_directory,
        standard_output,
        report,
    )
    .await
}

// ADR 0013
async fn stream(
    program: &Path,
    arguments: &[String],
    environment: &[(String, String)],
    working_directory: Option<&Path>,
    standard_output: StandardOutput,
    report: &RunReport,
) -> Result<CommandOutput> {
    let speaking_for = entry_of_this_task();
    report.child_line(
        speaking_for.as_ref(),
        &rendered_invocation(program, arguments),
    );

    let mut command = tokio::process::Command::from(child(program, arguments, environment));
    if let Some(directory) = working_directory {
        command.current_dir(directory);
    }
    let mut child = command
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

    let show = |line: &str| report.child_line(speaking_for.as_ref(), line);
    let (standard_output, standard_error) = tokio::join!(
        drain(piped_output, report, |line| match standard_output {
            StandardOutput::Shown => show(line),
            StandardOutput::ReadByTheCaller => {}
        }),
        drain(piped_error, report, show)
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

async fn drain(source: impl AsyncRead + Unpin, report: &RunReport, show: impl Fn(&str)) -> String {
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
        show(line.trim_end_matches(['\r', '\n']));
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

// 2026-12-31: with a program still running from `tool.exe.superseded`, that file could be neither
// deleted nor renamed over, while the `tool.exe` running beside it could be renamed to
// `tool.exe.2.superseded`. Windows 11.
fn displace(destination: &Path) -> Result<PathBuf, UnmovedProgram> {
    let superseded = superseded_names(destination)
        .find(|name| {
            let _ = fs::remove_file(name);
            name.symlink_metadata().is_err()
        })
        .expect("a directory holds finitely many files");

    fs::rename(destination, &superseded)
        .map(|()| superseded)
        .map_err(|refused| UnmovedProgram {
            path: destination.to_path_buf(),
            reason: refused.to_string(),
        })
}

fn swapped_in(
    destination: &Path,
    write_the_replacement: impl FnOnce(&Path) -> Result<()>,
) -> Result<Placement<UnmovedProgram>> {
    let incoming = incoming_name(destination);
    if let Err(unwritten) = write_the_replacement(&incoming) {
        let _ = fs::remove_file(&incoming);
        return Err(unwritten);
    }
    let moved_onto_the_name = || {
        fs::rename(&incoming, destination).with_context(|| {
            format!(
                "Could not move {} onto {}",
                incoming.display(),
                destination.display()
            )
        })
    };
    let Err(refused) = moved_onto_the_name() else {
        return Ok(Placement::Placed);
    };
    if destination.symlink_metadata().is_err() {
        let _ = fs::remove_file(&incoming);
        return Err(refused);
    }

    let superseded = match displace(destination) {
        Ok(superseded) => superseded,
        Err(unmoved) => {
            let _ = fs::remove_file(&incoming);
            return Ok(Placement::Stopped(unmoved));
        }
    };
    moved_onto_the_name()
        .map(|()| Placement::Placed)
        .map_err(|failure| failure_after(restore(&superseded, destination), failure))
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
        self.each_put_back().into_iter().collect()
    }

    fn restoring(self, failure: anyhow::Error) -> anyhow::Error {
        self.each_put_back()
            .into_iter()
            .fold(failure, |failure, put_back| {
                failure_after(put_back, failure)
            })
    }

    fn each_put_back(self) -> Vec<Result<()>> {
        for placeholder in &self.placeholders {
            let _ = fs::remove_file(placeholder);
        }
        self.moved
            .iter()
            .map(|(aside, file)| {
                fs::rename(aside, file).with_context(|| {
                    format!(
                        "Could not move {} back onto {}",
                        aside.display(),
                        file.display()
                    )
                })
            })
            .collect()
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
            return Err(kept.restoring(failure));
        }
    }
    Ok(kept)
}

fn placed_from(staged: &Path, destination_directory: &Path) -> Result<Placement<UnmovedPrograms>> {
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
    placed_onto(destination_directory, &built)
}

// ADR 0022
fn placed_onto(
    destination_directory: &Path,
    binaries: &[PathBuf],
) -> Result<Placement<UnmovedPrograms>> {
    fs::create_dir_all(destination_directory)
        .with_context(|| format!("Could not create {}", destination_directory.display()))?;

    let mut unmoved = Vec::new();
    for binary in binaries {
        let destination = destination_directory.join(binary.file_name().unwrap_or_default());
        let swapped = swapped_in(&destination, |incoming| {
            fs::copy(binary, incoming)
                .map(|_| ())
                .with_context(|| format!("Could not copy {}", binary.display()))
        })?;
        match swapped {
            Placement::Placed => superseded_names(&destination)
                .take_while(|superseded| superseded.symlink_metadata().is_ok())
                .for_each(|superseded| {
                    let _ = fs::remove_file(superseded);
                }),
            Placement::Stopped(program) => unmoved.push(program),
        }
    }
    Ok(UnmovedPrograms::among(unmoved).map_or(Placement::Placed, Placement::Stopped))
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

struct ImagesOnDisk<'report> {
    report: &'report RunReport,
}

impl RunningImages for ImagesOnDisk<'_> {
    fn displace(&self, destination: &Path) -> Result<PathBuf, UnmovedProgram> {
        let superseded = displace(destination)?;
        self.report
            .note(&format!("displaced {}", destination.display()));
        Ok(superseded)
    }

    fn restore(&self, superseded: &Path, destination: &Path) -> Result<()> {
        restore(superseded, destination)
    }
}

async fn run_installer_at(installer_path: &Path, report: &RunReport) -> Result<()> {
    let output = stream(
        installer_path,
        &[],
        &[],
        None,
        StandardOutput::Shown,
        report,
    )
    .await?;

    match output.exited.succeeded() {
        true => Ok(()),
        false => Err(output.failure_of(&installer_path.display())),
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

    link_swapped_in(link_path, |incoming| {
        create_link(incoming, target_path).with_context(|| {
            format!(
                "Could not link {} to {}",
                link_path.display(),
                target_path.display()
            )
        })
    })
}

fn link_swapped_in(
    link_path: &Path,
    create_the_replacement: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    existing_link(link_path)?;
    let incoming = incoming_name(link_path);
    replace_existing_link(&incoming)?;
    create_the_replacement(&incoming)?;

    replace_existing_link(link_path)
        .and_then(|()| {
            fs::rename(&incoming, link_path).with_context(|| {
                format!(
                    "Could not move {} onto {}",
                    incoming.display(),
                    link_path.display()
                )
            })
        })
        .inspect_err(|_| {
            let _ = replace_existing_link(&incoming);
        })
}

fn placed_or_refused(
    acted: Result<()>,
    work: impl FnOnce() -> Result<ElevatedWork>,
) -> Result<Placement<PrivilegeRefusal>> {
    let Err(failure) = acted else {
        return Ok(Placement::Placed);
    };
    let met: Vec<OsError> = failure
        .chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .filter_map(std::io::Error::raw_os_error)
        .map(OsError)
        .collect();
    if met.is_empty() {
        return Err(failure);
    }

    let work = match work() {
        Ok(work) => work,
        Err(undescribed) => return Err(failure.context(format!("{undescribed:#}"))),
    };
    met.into_iter()
        .find_map(|met| PrivilegeRefusal::of(work.clone(), met))
        .map(Placement::Stopped)
        .ok_or(failure)
}

#[cfg(target_family = "windows")]
fn this_process_is_elevated() -> Result<bool> {
    privileges::this_process_is_elevated()
}

#[cfg(target_family = "unix")]
fn this_process_is_elevated() -> Result<bool> {
    Ok(false)
}

fn cargo_home(named: Option<OsString>, home_directory: &Path) -> PathBuf {
    match named.filter(|named| !named.is_empty()) {
        Some(cargo_home) => PathBuf::from(cargo_home),
        None => home_directory.join(".cargo"),
    }
}

fn is_a_superseded_image(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == SUPERSEDED_EXTENSION)
        && path.is_file()
}

fn sweep(superseded_images: &[Result<PathBuf, FileReadFailure>], report: &RunReport) {
    for image in superseded_images {
        let image = match image {
            Ok(image) => image,
            Err(failure) => {
                report.note(&format!("could not look for superseded images: {failure}"));
                continue;
            }
        };
        let removed = fs::remove_file(image);
        let image = image.display();
        report.note(&match removed {
            Ok(()) => format!("removed {image}"),
            Err(error) => format!("could not remove {image}: {error}"),
        });
    }
}

fn read_text_file(path: &Path) -> Result<Option<String>, FileReadFailure> {
    persisted_file::read_if_present(path).map_err(|error| FileReadFailure::of(path, error))
}

fn git_arguments(directory: &Path, arguments: &[&str]) -> Vec<String> {
    ["-C".to_owned(), directory.display().to_string()]
        .into_iter()
        .chain(arguments.iter().map(|argument| (*argument).to_owned()))
        .collect()
}

fn program_is_on_path(program: &str) -> bool {
    let extensions = extensions_beside_none(env::var_os("PATHEXT"), Platform::this_machine());
    env::var_os("PATH").is_some_and(|search_path| {
        find_program(program, &search_path, &extensions, &Path::is_file).is_some()
    })
}

fn extensions_beside_none(path_extensions: Option<OsString>, platform: Platform) -> Vec<OsString> {
    std::iter::once(OsString::new())
        .chain(executable_extensions(path_extensions, platform))
        .collect()
}

// 2026-12-28: `cmd` reads the `\"` that escapes a quote for other programs as two characters, so
// `mkdir` of a quoted path holding a space exited 1. Windows 11.
#[cfg(target_family = "windows")]
fn hand_over(command: &mut ProcessCommand, program: &Path, arguments: &[String]) {
    use std::os::windows::process::CommandExt;

    if program != Path::new(configuration::Shell::CommandPrompt.program()) {
        command.args(arguments);
        return;
    }
    for argument in arguments {
        command.raw_arg(argument);
    }
}

#[cfg(not(target_family = "windows"))]
fn hand_over(command: &mut ProcessCommand, _program: &Path, arguments: &[String]) {
    command.args(arguments);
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
    let extensions = executable_extensions(env::var_os("PATHEXT"), Platform::this_machine());
    search_path
        .and_then(|search_path| {
            find_program(
                &program.to_string_lossy(),
                &search_path,
                &extensions,
                &Path::is_file,
            )
        })
        .unwrap_or_else(|| program.to_path_buf())
}

impl ReadMachine for LocalMachine<'_> {
    fn home_directory(&self) -> &Path {
        &self.home_directory
    }

    fn tool_directory(&self) -> &Path {
        &self.tool_directory
    }

    fn superseded_images(&self) -> Vec<Result<PathBuf, FileReadFailure>> {
        let mut images = Vec::new();
        let mut unread = Vec::new();
        for directory in self.displacement_directories() {
            match self.directory_entries(&directory) {
                Ok(entries) => images.extend(
                    entries
                        .into_iter()
                        .filter(|entry| is_a_superseded_image(entry)),
                ),
                Err(failure) => unread.push(failure),
            }
        }
        images.sort();

        images
            .into_iter()
            .map(Ok)
            .chain(unread.into_iter().map(Err))
            .collect()
    }

    fn displacement_directories(&self) -> Vec<PathBuf> {
        vec![self.cargo_binaries_directory(), self.binaries_directory()]
    }

    fn path_exists(&self, path: &Path) -> bool {
        path.symlink_metadata().is_ok()
    }

    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        fs::read_link(path).ok()
    }

    fn directory_entries(&self, directory: &Path) -> Result<Vec<PathBuf>, FileReadFailure> {
        let listed = fs::read_dir(directory).and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        });
        match listed {
            Ok(entries) => Ok(entries),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(FileReadFailure::of(directory, error)),
        }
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
    ) -> Result<Option<TrackedWorkspace>, WorkspaceReadFailure> {
        workspace::read(repository_path, &self.cargo_home, self.report)
    }

    fn read_cargo_workspace_at(
        &self,
        repository_path: &Path,
        revision: &Commit,
    ) -> Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure> {
        workspace::read_at(repository_path, revision, &self.cargo_home, self.report)
    }

    fn resolve_commit(
        &self,
        repository_path: &Path,
        commit: &Commit,
    ) -> Result<Presence, Unreadable> {
        workspace::resolve_commit(repository_path, commit)
    }

    fn cargo_binaries_directory(&self) -> PathBuf {
        self.cargo_home.join("bin")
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
                arguments,
                contains,
            } => {
                let command_line = CommandLine::from(ShellCommand {
                    shell: *shell,
                    arguments,
                });
                let output = capture(
                    Path::new(command_line.program),
                    &command_line.arguments,
                    self.report,
                )?;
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

    async fn latest_release(
        &self,
        repository: &GitHubRepository,
        reached: &estates::Reached<estates::Read>,
    ) -> Result<Option<ReleaseReading>, ReleaseReadFailure> {
        let client = self
            .reading_clients
            .reaching(&self.gh, reached)
            .map_err(|cause| ReleaseReadFailure::ClientRefused {
                repository: repository.clone(),
                account: reached.account().clone(),
                cause,
            })?;
        latest_release_through(&client, repository).await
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

    fn assess_sign_in(
        &self,
        account: &estates::Account,
    ) -> Result<estates::Assessment, estates::TokenRefused> {
        self.gh.assess(account)
    }

    fn held_logins(&self) -> Result<Vec<estates::Account>, estates::HeldUnread> {
        self.gh.held_logins()
    }

    async fn source_head(
        &self,
        repository: &GitHubRepository,
        reached: &estates::Reached<estates::Read>,
    ) -> Result<crate::machine::SourceHead, crate::machine::HeadUnread> {
        let client = self
            .reading_clients
            .reaching(&self.gh, reached)
            .map_err(crate::machine::HeadUnread::Unasked)?;
        let at = crate::github::head_commit(repository, &client).await?;
        Ok(crate::machine::SourceHead { at, client })
    }

    async fn newest_published_crate(
        &self,
        crate_name: &PackageName,
    ) -> Result<CrateVersion, CrateIndexReadFailure> {
        newest_published_through(
            &self.http_client,
            crate_index_reading::SPARSE_INDEX,
            crate_name,
        )
        .await
    }

    fn report_version(
        &self,
        binary_path: &Path,
        arguments: &[String],
    ) -> Result<CommandOutput, VersionReportFailure> {
        capture_within(
            binary_path,
            arguments,
            VERSION_REPORT_DEADLINE,
            &SystemClock,
            self.report,
        )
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
    ) -> Result<Option<SetVariable>, RegistryReadFailure> {
        environment::read_variable(name)
    }

    fn read_dart_mirrors(&self) -> Result<DartMirrors, FileReadFailure> {
        dart::mirrors(&self.dart_locations())
    }

    fn read_dart_package(
        &self,
        package: &DartPackage,
        mirrors: &DartMirrors,
    ) -> Result<DartReading, DartReadFailure> {
        dart::read(
            &self.dart_locations(),
            package,
            mirrors,
            &dart::MirrorsAskedOfGit {
                report: self.report,
            },
        )
    }
}

impl WriteMachine for LocalMachine<'_> {
    fn create_link(
        &self,
        link_path: &Path,
        target_path: &Path,
    ) -> Result<Placement<PrivilegeRefusal>> {
        placed_or_refused(place_link(link_path, target_path), || {
            Ok(ElevatedWork::Link {
                link_path: link_path.to_path_buf(),
                target_path: target_path.to_path_buf(),
            })
        })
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
        persisted_file::write_atomically(path, contents)
            .with_context(|| format!("Could not write {}", path.display()))
    }

    async fn clone_repository(
        &self,
        clone: &RepositoryClone,
        clone_directory: &Path,
        answer: &ReadAnswer,
    ) -> Result<()> {
        let repository = &clone.repository;
        let url = repository.url();
        let history = CloneHistory::from(clone);
        let directory = clone_directory.to_path_buf();
        let credential = off_the_runtime(self.git_credential(answer)).await?;

        let progress = Arc::new(self.report.receiving_objects("cloning", repository));
        let received = ObjectsReceived::shown_by(Arc::clone(&progress));
        let (asked, home) = (url.clone(), self.home_directory.clone());
        let cloned = off_the_runtime(move || {
            git::clone(
                NewClone {
                    url: &asked,
                    directory: &directory,
                    history,
                },
                &GitConfiguration::of_this_machine(&home),
                &credential,
                received,
            )
        })
        .await;

        progress.finish(match &cloned {
            Ok(()) => format!("cloned {repository}"),
            Err(_) => format!("did not clone {repository}"),
        });
        cloned
            .map_err(|failed| {
                for left in &failed.left_behind {
                    self.report.note(&format!(
                        "the failed clone of {repository} left {} behind: {}",
                        left.path.display(),
                        left.error
                    ));
                }
                failed.failure
            })
            .with_context(|| format!("Could not clone {url} into {}", clone_directory.display()))
    }

    async fn deepen_clone(
        &self,
        repository: &GitHubRepository,
        clone_directory: &Path,
        answer: &ReadAnswer,
    ) -> Result<()> {
        let credential = self.git_credential(answer);
        let progress = Arc::new(self.report.receiving_objects("deepening", repository));
        let received = ObjectsReceived::shown_by(Arc::clone(&progress));
        let (directory, declared) = (clone_directory.to_path_buf(), repository.clone());
        let deepened = off_the_runtime(move || {
            git::deepen(
                DeclaredClone {
                    directory: &directory,
                    repository: &declared,
                },
                credential,
                received,
            )
        })
        .await;

        progress.finish(match &deepened {
            Ok(()) => format!("deepened {repository}"),
            Err(_) => format!("did not deepen {repository}"),
        });
        deepened.with_context(|| {
            format!(
                "Could not fetch the whole history of {repository} into {}",
                clone_directory.display()
            )
        })
    }

    async fn fetch_tracked_branch(
        &self,
        clone_directory: &Path,
        repository: &GitHubRepository,
        answer: &ReadAnswer,
        deadline: Deadline,
    ) -> Option<FetchOutcome> {
        let tracked = match TrackedBranch::of(DeclaredClone {
            directory: clone_directory,
            repository,
        }) {
            Ok(Some(tracked)) => tracked,
            Ok(None) => return None,
            Err(unread) => return Some(FetchOutcome::Unfetched(unread)),
        };
        let credential = self.git_credential_before(deadline, answer);
        let allowance = Allowance::until(deadline);
        let progress = Arc::new(self.report.receiving_objects("fetching", repository));

        let fetching = tokio::task::spawn_blocking({
            let received = ObjectsReceived::shown_by(Arc::clone(&progress));
            let (directory, declared) = (clone_directory.to_path_buf(), repository.clone());
            let allowance = allowance.clone();
            move || {
                git::fetch(
                    DeclaredClone {
                        directory: &directory,
                        repository: &declared,
                    },
                    &tracked,
                    &allowance,
                    credential,
                    received,
                )
            }
        });
        let fetched = allowance.held_to(fetching).await;

        progress.finish(match &fetched {
            FetchOutcome::Fetched => format!("fetched {repository}"),
            FetchOutcome::Unfetched(_) => format!("did not fetch {repository}"),
        });
        Some(fetched)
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

        let file = self.download(&url, &file_name).await?;
        Ok(Downloaded::fetched(installer.clone(), file))
    }

    async fn install_application(
        &self,
        downloaded: Downloaded<Installer>,
    ) -> Result<Placement<PrivilegeRefusal>> {
        let placement = self.run_installer(downloaded.path()).await;
        self.installers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(downloaded.into_file());
        placement
    }

    #[cfg(target_family = "windows")]
    async fn run_elevated<Asker: Copy>(
        &self,
        batch: &ElevatedBatch<Asker>,
    ) -> Result<Elevation<Asker>> {
        elevation::run_elevated(batch, self.report).await
    }

    #[cfg(target_family = "unix")]
    async fn run_elevated<Asker: Copy>(
        &self,
        _batch: &ElevatedBatch<Asker>,
    ) -> Result<Elevation<Asker>> {
        bail!("Elevation is asked for only on Windows")
    }

    async fn download_released_binary(
        &self,
        binary: &ReleasedBinary,
        asset: &ReleaseAsset,
    ) -> Result<Downloaded<ReleasedBinary>> {
        let file = self.download(&asset.download_url, &asset.name).await?;
        Ok(Downloaded::fetched(binary.clone(), file))
    }

    fn sign_in(
        &self,
        within: Duration,
    ) -> Result<estates::Reached<estates::Read>, estates::SignInRefused> {
        let reached = self.gh.sign_in(within)?;
        self.reading_clients.forget(reached.account());
        Ok(reached)
    }

    async fn install_gh(&self, asset: &ReleaseAsset, destination: &Path) -> Result<()> {
        let archive = self.download(&asset.download_url, &asset.name).await?;
        let contents = gh_out_of(archive.path())?;
        drop(archive);
        if let Some(directory) = destination.parent() {
            fs::create_dir_all(directory)
                .with_context(|| format!("Could not create {}", directory.display()))?;
        }
        placed_whole(destination, |incoming| {
            place_executable(incoming, &contents)
        })
    }

    fn install_released_binary(
        &self,
        downloaded: Downloaded<ReleasedBinary>,
    ) -> Result<Placement<UnmovedProgram>> {
        let binary = downloaded.declared();
        let contents = read_archive_entry(downloaded.path(), &binary.entry)?;
        let installed_path = binary.path_within(&self.binaries_directory());
        drop(downloaded);

        fs::create_dir_all(self.binaries_directory())
            .with_context(|| format!("Could not create {}", self.binaries_directory().display()))?;

        // ADR 0022
        swapped_in(&installed_path, |incoming| {
            place_executable(incoming, &contents)
        })
    }

    fn put_on_search_path(&self, directory: &Path) -> Result<()> {
        environment::put_on_search_path(directory)
    }

    #[cfg(target_family = "windows")]
    fn put_first_on_machine_search_path(
        &self,
        directory: &Path,
    ) -> Result<Placement<PrivilegeRefusal>> {
        placed_or_refused(
            environment::put_first_on_machine_search_path(directory),
            || {
                Ok(ElevatedWork::MachineSearchPathFront {
                    directory: directory.to_path_buf(),
                })
            },
        )
    }

    fn set_environment_variable(&self, name: &VariableName, value: &VariableValue) -> Result<()> {
        environment::set_variable(name, value)
    }

    async fn update_winget_sources(&self) -> Result<()> {
        self.run_to_success(&updating_winget_sources()).await
    }

    async fn run_winget(&self, command: &WingetCommand) -> Result<Placement<WingetObstacle>> {
        self.run_package_command(command).await
    }

    async fn run_uv(&self, command: &UvCommand) -> Result<Placement<UvObstacle>> {
        self.run_package_command(command).await
    }

    async fn install_dart_package(
        &self,
        install: &DartInstall,
    ) -> Result<Placement<DartBundleInUse>> {
        self.run_package_command(install).await
    }

    async fn update_dotnet_tool(&self, update: &DotnetToolUpdate) -> Result<Placement<Infallible>> {
        self.run_package_command(update).await
    }

    async fn run_fvm(&self, command: &FvmCommand) -> Result<Placement<Infallible>> {
        self.run_package_command(command).await
    }

    async fn install_cargo_package(
        &self,
        install: &CargoInstall,
    ) -> Result<Placement<UnmovedProgram>> {
        let command_line = install.command_line();
        let images = ImagesOnDisk {
            report: self.report,
        };
        install
            .placement_over(&images, async || self.run(&command_line).await)
            .await
    }

    async fn install_workspace_member(
        &self,
        install: &MemberInstall,
    ) -> Result<Placement<UnmovedPrograms>> {
        member_build::install(
            install,
            &self.build_cache_directory(),
            &self.cargo_binaries_directory(),
            self.report,
        )
        .await
    }

    async fn untrack_cargo_record(&self, untracking: &RecordUntracking) -> Result<()> {
        let files: Vec<PathBuf> = untracking
            .binary_files
            .iter()
            .map(|file| self.cargo_binaries_directory().join(file))
            .collect();
        let kept = kept_aside(&files)?;

        let command_line = untracking.command_line();
        match self.run(&command_line).await {
            Ok(output) if output.exited.succeeded() => kept.put_back(),
            Ok(output) => Err(kept.restoring(output.failure_of(&command_line))),
            Err(failure) => Err(kept.restoring(failure)),
        }
    }

    fn reap_builds_except(&self, kept: &KeptBuilds) {
        let build_cache = self.build_cache_directory();
        let reaped = match builds_reaped(&build_cache, &kept.directories_in(&build_cache)) {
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

    async fn build_workspace_members(&self, build: &WorkspaceBuild<'_>) -> WorkspaceBuilt {
        member_build::build(build, &self.build_cache_directory(), self.report).await
    }

    fn place_built_member(&self, built: &BuiltMember) -> Result<Placement<UnmovedPrograms>> {
        member_build::place(built, &self.cargo_binaries_directory())
    }

    async fn remove_claude_mcp_server(&self, server: &ClaudeMcpServer) -> Result<Removal> {
        let command_line = claude_mcp::removing(server);
        let output = self.run(&command_line).await?;
        Removal::read(&output).ok_or_else(|| output.failure_of(&command_line))
    }

    async fn add_claude_mcp_server(&self, server: &ClaudeMcpServer) -> Result<()> {
        self.run_to_success(&claude_mcp::adding(server)).await
    }

    fn sweep_superseded_images(&self) {
        sweep(&self.superseded_images(), self.report);
    }

    async fn run_declared_command(&self, command: ShellCommand<'_>) -> Result<()> {
        self.run_to_success(&CommandLine::from(command)).await
    }
}

impl WriteSource for LocalMachine<'_> {
    fn rewrite(&self, migration: &Migration) -> Result<()> {
        rewrite_unless_edited(migration)
    }
}

pub fn rewrite_unless_edited(migration: &Migration) -> Result<()> {
    let path = migration.path();
    let held = fs::read_to_string(path)
        .with_context(|| format!("Could not read {} before rewriting it", path.display()))?;
    persisted_file::write_atomically(path, migration.over(&held)?)
        .with_context(|| format!("Could not rewrite {}", path.display()))
}

// ADR 0005
fn existing_link(link_path: &Path) -> Result<Option<fs::Metadata>> {
    let Ok(metadata) = link_path.symlink_metadata() else {
        return Ok(None);
    };

    if !metadata.file_type().is_symlink() {
        bail!(
            "{} already exists and is not a link. Move it aside to let the dotfiles repository \
             own it; this tool will not delete something it did not create.",
            link_path.display()
        );
    }
    Ok(Some(metadata))
}

fn replace_existing_link(link_path: &Path) -> Result<()> {
    let Some(metadata) = existing_link(link_path)? else {
        return Ok(());
    };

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
    let owner = repository.owner.as_declared();
    let name = repository.repository.as_ref();
    let asked = client.repos(owner, name).releases().get_latest().await;

    let release = match asked {
        Ok(release) => release,
        Err(error) => {
            let refused_with = match &error {
                octocrab::Error::GitHub { source, .. } => Some(source.status_code),
                _ => None,
            };
            return release_reading::without_a_release(repository, refused_with, error);
        }
    };

    let assets = release
        .assets
        .into_iter()
        .map(|asset| ReleaseAsset {
            name: asset.name,
            download_url: asset.browser_download_url,
        })
        .collect();
    ReleaseReading::tagged(repository, release.tag_name, assets).map(Some)
}

async fn newest_published_through(
    client: &Client,
    index: &str,
    crate_name: &PackageName,
) -> Result<CrateVersion, CrateIndexReadFailure> {
    let address = format!("{index}/{}", crate_index_reading::index_file_of(crate_name));
    let response =
        client
            .get(&address)
            .send()
            .await
            .map_err(|error| CrateIndexReadFailure::Unasked {
                crate_name: crate_name.clone(),
                error: Arc::new(error),
            })?;
    crate_index_reading::listing_answered_with(crate_name, response.status())?;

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
        let mut held = None;
        for entry in archive
            .entries()
            .with_context(|| format!("Could not read {} as a tarball", archive_path.display()))?
        {
            let mut entry = entry?;
            if held.is_none() && is_gh_entry(&entry.path()?.to_string_lossy()) {
                let mut contents = Vec::new();
                entry.read_to_end(&mut contents)?;
                held = Some(contents);
            }
        }
        std::io::copy(&mut archive.into_inner(), &mut std::io::sink())
            .with_context(|| format!("{} is damaged", archive_path.display()))?;
        return held.ok_or_else(unheld);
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
        Placement::Stopped(unmoved) => Err(unmoved.into()),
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

#[derive(Default)]
struct ReadingClients(Mutex<BTreeMap<estates::Account, Arc<octocrab::Octocrab>>>);

impl ReadingClients {
    fn reaching(
        &self,
        gh: &estates::Gh,
        reached: &estates::Reached<estates::Read>,
    ) -> Result<Arc<octocrab::Octocrab>, String> {
        self.kept_or(reached.account(), || client_reading(gh, reached))
    }

    fn kept_or(
        &self,
        account: &estates::Account,
        built: impl FnOnce() -> Result<Arc<octocrab::Octocrab>, String>,
    ) -> Result<Arc<octocrab::Octocrab>, String> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(client) = kept.get(account) {
            return Ok(Arc::clone(client));
        }
        let client = built()?;
        kept.insert(account.clone(), Arc::clone(&client));
        Ok(client)
    }

    fn forget(&self, account: &estates::Account) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(account);
    }
}

fn client_reading(
    gh: &estates::Gh,
    reached: &estates::Reached<estates::Read>,
) -> Result<Arc<octocrab::Octocrab>, String> {
    let token = gh.token(reached).map_err(|refused| refused.to_string())?;
    octocrab::Octocrab::builder()
        .personal_token(token.secret().clone())
        .build()
        .map(Arc::new)
        .map_err(|failure| failure.to_string())
}

fn gh_at(gh: &Path) -> estates::Gh {
    estates::Gh::at(gh.to_path_buf()).clearing(GH_SHARED_CONFIGURATION)
}

#[cfg(test)]
mod tests;
