use {
    crate::machine::{
        build_cache::KeptBuilds,
        build_reading::{BuiltMember, WorkspaceBuilt},
        clone_reading::CloneReadFailure,
        crate_index_reading::CrateIndexReadFailure,
        dart_reading::{DartLocations, DartMirrors, DartReadFailure, DartReading},
        environment_reading::{
            MachineSearchPath, RegistryReadFailure, SearchPathReading, SetVariable,
        },
        release_reading::{ReleaseReadFailure, ReleaseReading},
        workspace_reading::{TrackedWorkspace, WorkspaceReadFailure},
    },
    anyhow::Result,
    cargo_workspace::Fingerprint,
    configuration::{
        Answer, ClaudeMcpServer, CrateVersion, DartPackage, GitHubRepository, PackageName,
        PresenceCheck, ShellCommand, Tool, VariableName, VariableValue, path_folding,
    },
    git_names::Commit,
    git_reading::{Presence, Unreadable},
    std::{
        collections::BTreeMap,
        convert::Infallible,
        fmt::Display,
        io,
        path::{Path, PathBuf},
        process::ExitStatus,
        sync::Arc,
        time::Duration,
    },
    tempfile::TempDir,
    url::Url,
};

pub mod build_cache;
pub mod build_reading;
pub mod claude_mcp;
pub mod clone_fetching;
pub mod clone_reading;
mod command_line;
pub mod crate_index_reading;
pub mod dart_reading;
pub mod elevation;
pub mod environment_reading;
pub mod fvm_reading;
pub mod gix_failure;
pub mod invocation;
pub mod local;
pub mod package_commands;
pub mod placing;
pub mod release_reading;
pub mod workspace_reading;

pub use {
    claude_mcp::Removal,
    command_line::CommandLine,
    elevation::{
        Answered, Batched, ContentDigest, ElevatedBatch, ElevatedOutcome, ElevatedWork, Elevation,
        OsError, PrivilegeRefusal,
    },
    invocation::{
        CargoInstall, MemberInstall, ReadInvocation, RecordUntracking, WorkspaceBuild,
        WorkspaceSource,
    },
    package_commands::{
        DartBundleInUse, DartInstall, DotnetToolUpdate, FvmCommand, PackageCommand, UvCommand,
        UvObstacle, WingetCommand, WingetObstacle,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exited {
    Code(i32),
    WithoutCode,
}

impl Exited {
    pub fn succeeded(self) -> bool {
        match self {
            Exited::Code(code) => code == 0,
            Exited::WithoutCode => false,
        }
    }

    pub fn spelling(self) -> ExitSpelling {
        match self {
            Exited::Code(code) if code.is_negative() => {
                ExitSpelling::Hexadecimal(code.cast_unsigned())
            }
            Exited::Code(code) => ExitSpelling::Decimal(code),
            Exited::WithoutCode => ExitSpelling::WithoutCode,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitSpelling {
    Decimal(i32),
    Hexadecimal(u32),
    WithoutCode,
}

impl From<ExitStatus> for Exited {
    fn from(status: ExitStatus) -> Self {
        match status.code() {
            Some(code) => Exited::Code(code),
            None => Exited::WithoutCode,
        }
    }
}

impl Display for Exited {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.spelling() {
            ExitSpelling::Decimal(code) => write!(formatter, "exited with {code}"),
            ExitSpelling::Hexadecimal(code) => write!(formatter, "exited with {code:#X}"),
            ExitSpelling::WithoutCode => formatter.write_str("exited without a code"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub exited: Exited,
    pub standard_output: String,
    pub standard_error: String,
}

impl CommandOutput {
    pub fn failure_of(&self, command: &impl Display) -> anyhow::Error {
        CommandFailed {
            command: command.to_string(),
            output: self.clone(),
        }
        .into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{command} failed, {}:\n{}\n{}",
    .output.exited,
    .output.standard_output.trim(),
    .output.standard_error.trim()
)]
pub struct CommandFailed {
    pub command: String,
    pub output: CommandOutput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedExit {
    pub exited: Exited,
    pub standard_error: String,
}

impl From<&CommandOutput> for FailedExit {
    fn from(output: &CommandOutput) -> Self {
        Self {
            exited: output.exited,
            standard_error: output.standard_error.clone(),
        }
    }
}

impl Display for FailedExit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.exited, self.standard_error.trim())
    }
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{program} could not be run: {error}")]
pub struct ProgramStartFailure {
    pub program: PathBuf,
    #[source]
    pub error: Arc<io::Error>,
}

impl ProgramStartFailure {
    pub fn of(program: &Path, error: io::Error) -> Self {
        Self {
            program: program.to_path_buf(),
            error: Arc::new(error),
        }
    }
}

pub const VERSION_ARGUMENT: &str = "--version";

pub const VERSION_REPORT_DEADLINE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, thiserror::Error)]
pub enum VersionReportFailure {
    #[error("{0}")]
    NotStarted(#[source] ProgramStartFailure),
    #[error("{program} had not finished after {} seconds and was stopped", .waited.as_secs())]
    Unfinished { program: PathBuf, waited: Duration },
    #[error("what {program} printed could not be read: {error}")]
    OutputUnread {
        program: PathBuf,
        #[source]
        error: Arc<io::Error>,
    },
    #[error("`{VERSION_ARGUMENT}` failed, {0}")]
    Refused(FailedExit),
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{path} could not be read: {error}")]
pub struct FileReadFailure {
    pub path: PathBuf,
    #[source]
    pub error: Arc<io::Error>,
}

impl FileReadFailure {
    pub fn of(path: &Path, error: io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            error: Arc::new(error),
        }
    }
}

pub const SUPERSEDED_EXTENSION: &str = "superseded";

pub fn superseded_name(destination: &Path) -> PathBuf {
    destination.with_added_extension(SUPERSEDED_EXTENSION)
}

/// ```
/// # use {dotfiles_configurator::machine::superseded_names, std::path::{Path, PathBuf}};
/// let names: Vec<PathBuf> = superseded_names(Path::new("rg.exe")).take(3).collect();
///
/// assert_eq!(
///     names,
///     ["rg.exe.superseded", "rg.exe.2.superseded", "rg.exe.3.superseded"].map(PathBuf::from)
/// );
/// ```
pub fn superseded_names(destination: &Path) -> impl Iterator<Item = PathBuf> {
    let numbered = (2_u64..)
        .map(|number| superseded_name(&destination.with_added_extension(number.to_string())));
    std::iter::once(superseded_name(destination)).chain(numbered)
}

pub const INCOMING_EXTENSION: &str = "incoming";

pub fn incoming_name(destination: &Path) -> PathBuf {
    destination.with_added_extension(INCOMING_EXTENSION)
}

#[derive(Debug, Clone)]
pub struct SourceHead {
    pub at: configuration::GitCommit,
    pub client: std::sync::Arc<octocrab::Octocrab>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeadUnread {
    #[error("{0}")]
    Unreadable(String),
    #[error("GitHub could not be asked: {0}")]
    Unasked(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerDownload {
    pub url: Url,
    pub file_name: String,
}

#[derive(Debug)]
pub struct DownloadedFile {
    _folder: TempDir,
    path: PathBuf,
}

impl DownloadedFile {
    pub fn in_a_folder_of_its_own(name: &str) -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        Ok(Self {
            path: folder.path().join(name),
            _folder: folder,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Debug)]
pub struct Downloaded<Declared> {
    declared: Declared,
    file: DownloadedFile,
}

impl<Declared> Downloaded<Declared> {
    pub fn fetched(declared: Declared, file: DownloadedFile) -> Self {
        Self { declared, file }
    }

    pub fn declared(&self) -> &Declared {
        &self.declared
    }

    pub fn path(&self) -> &Path {
        self.file.path()
    }

    pub fn into_file(self) -> DownloadedFile {
        self.file
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Placement<Obstacle> {
    Placed,
    Stopped(Obstacle),
}

impl<Obstacle> Placement<Obstacle> {
    pub fn widened<Wider: From<Obstacle>>(self) -> Placement<Wider> {
        match self {
            Placement::Placed => Placement::Placed,
            Placement::Stopped(obstacle) => Placement::Stopped(Wider::from(obstacle)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{} could not be moved aside: {reason}", path.display())]
pub struct UnmovedProgram {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmovedPrograms {
    first: UnmovedProgram,
    others: Vec<UnmovedProgram>,
}

impl UnmovedPrograms {
    pub fn among(unmoved: impl IntoIterator<Item = UnmovedProgram>) -> Option<Self> {
        let mut unmoved = unmoved.into_iter();
        Some(Self {
            first: unmoved.next()?,
            others: unmoved.collect(),
        })
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(&self.first)
            .chain(&self.others)
            .map(|program| program.path.as_path())
    }
}

impl From<UnmovedProgram> for UnmovedPrograms {
    fn from(program: UnmovedProgram) -> Self {
        Self {
            first: program,
            others: Vec::new(),
        }
    }
}

impl Display for UnmovedPrograms {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.first)?;
        self.others
            .iter()
            .try_for_each(|program| write!(formatter, "; {program}"))
    }
}

// ADR 0006
pub trait ReadMachine {
    fn home_directory(&self) -> &Path;

    fn tool_directory(&self) -> &Path;

    fn superseded_images(&self) -> Vec<Result<PathBuf, FileReadFailure>>;

    fn path_exists(&self, path: &Path) -> bool;

    fn link_target(&self, path: &Path) -> Option<PathBuf>;

    fn directory_entries(&self, directory: &Path) -> Result<Vec<PathBuf>, FileReadFailure>;

    fn canonical_path(&self, path: &Path) -> Option<PathBuf>;

    fn tool_is_present(&self, tool: Tool) -> bool;

    fn is_elevated(&self) -> bool;

    /// The text held at `path`, where `Ok(None)` means nothing is there and an error means
    /// something is but could not be read as text.
    ///
    /// ```no_run
    /// # use {dotfiles_configurator::machine::ReadMachine, std::path::Path};
    /// # fn held_by(machine: &impl ReadMachine, path: &Path) -> String {
    /// match machine.text_file_at(path) {
    ///     Ok(Some(text)) => text,
    ///     Ok(None) => "the machine holds no such file".to_owned(),
    ///     Err(failure) => failure.to_string(),
    /// }
    /// # }
    /// ```
    fn text_file_at(&self, path: &Path) -> Result<Option<String>, FileReadFailure>;

    fn read(&self, invocation: &ReadInvocation) -> Result<CommandOutput, ProgramStartFailure>;

    fn read_cargo_workspace(
        &self,
        repository_path: &Path,
    ) -> Result<Option<TrackedWorkspace>, WorkspaceReadFailure>;

    // ADR 0040
    fn read_cargo_workspace_at(
        &self,
        repository_path: &Path,
        revision: &Commit,
    ) -> Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure>;

    fn resolve_commit(
        &self,
        repository_path: &Path,
        commit: &Commit,
    ) -> Result<Presence, Unreadable>;

    fn cargo_binaries_directory(&self) -> PathBuf;

    fn program_is_on_path(&self, program: &str) -> bool;

    // ADR 0006
    fn run_declared_check(
        &self,
        command: ShellCommand<'_>,
    ) -> Result<CommandOutput, ProgramStartFailure>;

    fn check_presence(&self, check: &PresenceCheck) -> Result<Option<Answer>, ProgramStartFailure> {
        check.answer(
            |candidate| self.path_exists(&self.resolve_against_home(candidate)),
            |program| self.program_is_on_path(program),
            |command| {
                self.run_declared_check(command)
                    .map(|output| output.standard_output)
            },
        )
    }

    fn clone_is_shallow(&self, clone_directory: &Path) -> Result<bool, CloneReadFailure>;

    /// The latest release a repository has published, or `None` where it has published none at
    /// all. A repository that could not be asked is an error rather than an empty answer.
    ///
    /// ```no_run
    /// # use {configuration::GitHubRepository, dotfiles_configurator::machine::ReadMachine};
    /// # use estates::{Reached, Read};
    /// # async fn has_published(
    /// #     machine: &impl ReadMachine,
    /// #     repository: &GitHubRepository,
    /// #     reached: &Reached<Read>,
    /// # ) -> anyhow::Result<bool> {
    /// Ok(machine.latest_release(repository, reached).await?.is_some())
    /// # }
    /// ```
    // ADR 0010
    fn latest_release(
        &self,
        repository: &GitHubRepository,
        reached: &estates::Reached<estates::Read>,
    ) -> impl std::future::Future<Output = Result<Option<ReleaseReading>, ReleaseReadFailure>>;

    fn latest_release_anonymously(
        &self,
        repository: &GitHubRepository,
    ) -> impl std::future::Future<Output = Result<Option<ReleaseReading>, ReleaseReadFailure>>;

    fn assess_sign_in(
        &self,
        account: &estates::Account,
    ) -> Result<estates::Assessment, estates::TokenRefused>;

    fn held_logins(&self) -> Result<Vec<estates::Account>, estates::HeldUnread>;

    fn source_head(
        &self,
        repository: &GitHubRepository,
        reached: &estates::Reached<estates::Read>,
    ) -> impl std::future::Future<Output = Result<SourceHead, HeadUnread>>;

    fn newest_published_crate(
        &self,
        crate_name: &PackageName,
    ) -> impl std::future::Future<Output = Result<CrateVersion, CrateIndexReadFailure>>;

    // ADR 0016
    fn report_version(
        &self,
        binary_path: &Path,
        arguments: &[String],
    ) -> Result<CommandOutput, VersionReportFailure>;

    // ADR 0017
    fn read_search_path(&self) -> Result<SearchPathReading, RegistryReadFailure>;

    fn read_machine_search_path(&self) -> Result<MachineSearchPath, RegistryReadFailure>;

    // ADR 0017
    fn read_environment_variable(
        &self,
        name: &VariableName,
    ) -> Result<Option<SetVariable>, RegistryReadFailure>;

    fn resolve_against_home(&self, path: &Path) -> PathBuf {
        path_folding::home_relative_path(self.home_directory(), path)
    }

    // ADR 0015
    fn binaries_directory(&self) -> PathBuf {
        self.tool_directory().join("bin")
    }

    fn build_cache_directory(&self) -> PathBuf {
        self.tool_directory().join("build-cache")
    }

    fn dart_locations(&self) -> DartLocations {
        let local_application_data = self.home_directory().join("AppData").join("Local");
        DartLocations {
            install_directory: local_application_data.join("Dart").join("install"),
            pub_cache_directory: local_application_data.join("Pub").join("Cache"),
        }
    }

    // ADR 0010
    fn read_dart_mirrors(&self) -> Result<DartMirrors, FileReadFailure>;

    fn read_dart_package(
        &self,
        package: &DartPackage,
        mirrors: &DartMirrors,
    ) -> Result<DartReading, DartReadFailure>;

    // ADR 0022
    fn displacement_directories(&self) -> Vec<PathBuf>;
}

pub trait WriteMachine: ReadMachine {
    fn sign_in(
        &self,
        within: std::time::Duration,
    ) -> Result<estates::Reached<estates::Read>, estates::SignInRefused>;

    fn create_link(
        &self,
        link_path: &Path,
        target_path: &Path,
    ) -> Result<Placement<PrivilegeRefusal>>;

    fn remove_link(&self, link_path: &Path) -> Result<()>;

    // ADR 0022
    fn remove_binary(&self, path: &Path) -> Result<()>;

    fn write_text_file(&self, path: &Path, contents: &str) -> Result<()>;

    fn clone_repository(
        &self,
        clone: &configuration::RepositoryClone,
        clone_directory: &Path,
        answer: &estates::ReadAnswer,
    ) -> impl std::future::Future<Output = Result<()>>;

    // ADR 0038
    fn deepen_clone(
        &self,
        repository: &GitHubRepository,
        clone_directory: &Path,
        answer: &estates::ReadAnswer,
    ) -> impl std::future::Future<Output = Result<()>>;

    // ADR 0056
    fn fetch_tracked_branch(
        &self,
        clone_directory: &Path,
        repository: &GitHubRepository,
        answer: &estates::ReadAnswer,
        deadline: clock::Deadline,
    ) -> impl std::future::Future<Output = Option<clone_fetching::FetchOutcome>>;

    fn download_installer(
        &self,
        installer: &configuration::Installer,
        download: &InstallerDownload,
    ) -> impl std::future::Future<Output = Result<Downloaded<configuration::Installer>>>;

    fn install_application(
        &self,
        downloaded: Downloaded<configuration::Installer>,
    ) -> impl std::future::Future<Output = Result<Placement<PrivilegeRefusal>>>;

    // ADR 0042
    fn run_elevated<Asker: Copy>(
        &self,
        batch: &ElevatedBatch<Asker>,
    ) -> impl std::future::Future<Output = Result<Elevation<Asker>>>;

    // ADR 0016
    fn download_released_binary(
        &self,
        binary: &configuration::ReleasedBinary,
        asset: &release_reading::ReleaseAsset,
    ) -> impl std::future::Future<Output = Result<Downloaded<configuration::ReleasedBinary>>>;

    fn install_gh(
        &self,
        asset: &release_reading::ReleaseAsset,
        destination: &Path,
    ) -> impl std::future::Future<Output = Result<()>>;

    // ADR 0016
    fn install_released_binary(
        &self,
        downloaded: Downloaded<configuration::ReleasedBinary>,
    ) -> Result<Placement<UnmovedProgram>>;

    /// Makes the search path carry a directory. The postcondition is membership, so calling it for
    /// a directory the path already carries changes nothing — which is what keeps two resources
    /// resolving to one directory from adding it twice within a single pass.
    ///
    /// ```no_run
    /// # use dotfiles_configurator::machine::WriteMachine;
    /// # use std::path::Path;
    /// # fn put(machine: &impl WriteMachine) -> anyhow::Result<()> {
    /// machine.put_on_search_path(Path::new("C:\\tools\\bin"))
    /// # }
    /// ```
    fn put_on_search_path(&self, directory: &Path) -> Result<()>;

    #[cfg(target_family = "windows")]
    fn put_first_on_machine_search_path(
        &self,
        directory: &Path,
    ) -> Result<Placement<PrivilegeRefusal>>;

    // ADR 0017
    fn set_environment_variable(&self, name: &VariableName, value: &VariableValue) -> Result<()>;

    fn update_winget_sources(&self) -> impl std::future::Future<Output = Result<()>>;

    fn run_winget(
        &self,
        command: &WingetCommand,
    ) -> impl std::future::Future<Output = Result<Placement<WingetObstacle>>>;

    // ADR 0033
    fn run_uv(
        &self,
        command: &UvCommand,
    ) -> impl std::future::Future<Output = Result<Placement<UvObstacle>>>;

    fn install_dart_package(
        &self,
        install: &DartInstall,
    ) -> impl std::future::Future<Output = Result<Placement<DartBundleInUse>>>;

    fn update_dotnet_tool(
        &self,
        update: &DotnetToolUpdate,
    ) -> impl std::future::Future<Output = Result<Placement<Infallible>>>;

    fn run_fvm(
        &self,
        command: &FvmCommand,
    ) -> impl std::future::Future<Output = Result<Placement<Infallible>>>;

    fn install_cargo_package(
        &self,
        install: &CargoInstall,
    ) -> impl std::future::Future<Output = Result<Placement<UnmovedProgram>>>;

    fn install_workspace_member(
        &self,
        install: &MemberInstall,
    ) -> impl std::future::Future<Output = Result<Placement<UnmovedPrograms>>>;

    fn untrack_cargo_record(
        &self,
        untracking: &RecordUntracking,
    ) -> impl std::future::Future<Output = Result<()>>;

    // ADR 0060
    fn reap_builds_except(&self, kept: &KeptBuilds);

    fn build_workspace_members(
        &self,
        build: &WorkspaceBuild<'_>,
    ) -> impl std::future::Future<Output = WorkspaceBuilt>;

    // ADR 0060
    fn place_built_member(&self, built: &BuiltMember) -> Result<Placement<UnmovedPrograms>>;

    fn remove_claude_mcp_server(
        &self,
        server: &ClaudeMcpServer,
    ) -> impl std::future::Future<Output = Result<Removal>>;

    fn add_claude_mcp_server(
        &self,
        server: &ClaudeMcpServer,
    ) -> impl std::future::Future<Output = Result<()>>;

    fn sweep_superseded_images(&self);

    fn run_declared_command(
        &self,
        command: ShellCommand<'_>,
    ) -> impl std::future::Future<Output = Result<()>>;
}

#[cfg(test)]
mod tests;
