use {
    crate::{
        configuration::{
            Answer, CrateName, CrateVersion, DartPackage, GitHubRepository, McpServerName,
            PresenceCheck, Shell, Tool, VariableName, VariableValue, path_folding,
        },
        machine::{
            build_cache::KeptBuilds,
            build_reading::{BuiltMember, WorkspaceBuilt},
            clone_reading::CloneReadFailure,
            crate_index_reading::CrateIndexReadFailure,
            dart_reading::{DartLocations, DartMirrors, DartReadFailure, DartReading},
            environment_reading::{MachineSearchPath, RegistryReadFailure, SearchPathReading},
            release_reading::{ReleaseReadFailure, ReleaseReading},
            workspace_reading::{Fingerprint, Revision, WorkspaceReadFailure, WorkspaceReading},
        },
    },
    anyhow::Result,
    std::{
        collections::BTreeMap,
        error::Error,
        fmt::Display,
        io,
        path::{Path, PathBuf},
        process::ExitStatus,
        sync::Arc,
        time::Duration,
    },
    tempfile::TempDir,
};

pub mod build_cache;
pub mod build_reading;
pub mod clone_reading;
pub mod crate_index_reading;
pub mod dart_reading;
pub mod elevation;
pub mod environment_reading;
pub mod fvm_reading;
pub mod invocation;
pub mod local;
pub mod placing;
pub mod release_reading;
pub mod workspace_reading;

pub use {
    elevation::{
        Batched, ContentDigest, ElevatedBatch, ElevatedOutcome, ElevatedWork, Elevation, OsError,
        PrivilegeRefusal,
    },
    invocation::{
        DisplacingInvocation, MemberInstall, ReadInvocation, RecordUntracking, RefusedCopy,
        ReplacementCommands, ReplacingInvocation, ResolvedCargoSource, WorkspaceBuild,
        WorkspaceSource, WriteInvocation,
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
        match self {
            Exited::Code(code) if code.is_negative() => {
                write!(formatter, "exited with {:#X}", code.cast_unsigned())
            }
            Exited::Code(code) => write!(formatter, "exited with {code}"),
            Exited::WithoutCode => formatter.write_str("exited without a code"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub exited: Exited,
    pub standard_output: String,
    pub standard_error: String,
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

#[derive(Debug, Clone)]
pub struct ProgramStartFailure {
    pub program: PathBuf,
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

impl Display for ProgramStartFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} could not be run: {}",
            self.program.display(),
            self.error
        )
    }
}

impl Error for ProgramStartFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.error.as_ref())
    }
}

pub const VERSION_REPORT_DEADLINE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub enum VersionReportFailure {
    NotStarted(ProgramStartFailure),
    Unfinished { program: PathBuf, waited: Duration },
}

impl Display for VersionReportFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VersionReportFailure::NotStarted(failure) => Display::fmt(failure, formatter),
            VersionReportFailure::Unfinished { program, waited } => write!(
                formatter,
                "{} had not finished after {} seconds and was stopped",
                program.display(),
                waited.as_secs()
            ),
        }
    }
}

impl Error for VersionReportFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            VersionReportFailure::NotStarted(failure) => Some(failure),
            VersionReportFailure::Unfinished { .. } => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileReadFailure {
    pub path: PathBuf,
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

impl Display for FileReadFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} could not be read: {}",
            self.path.display(),
            self.error
        )
    }
}

impl Error for FileReadFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.error.as_ref())
    }
}

pub const SUPERSEDED_SUFFIX: &str = ".superseded";

pub fn superseded_name(destination: &Path) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_os_string();
    name.push(SUPERSEDED_SUFFIX);

    destination.with_file_name(name)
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
    let numbered = (2_u64..).map(|number| {
        let mut name = destination.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{number}{SUPERSEDED_SUFFIX}"));

        destination.with_file_name(name)
    });
    std::iter::once(superseded_name(destination)).chain(numbered)
}

pub const INCOMING_SUFFIX: &str = ".incoming";

pub fn incoming_name(destination: &Path) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_os_string();
    name.push(INCOMING_SUFFIX);

    destination.with_file_name(name)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeadUnread {
    #[error("{0}")]
    Unreadable(String),
    #[error("GitHub could not be asked: {0}")]
    Unasked(String),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldReason {
    BeingExecuted(PathBuf),
    NotMovedAside(UnmovedPrograms),
    ElevationDeclined,
    ReportedInUse(String),
    UpgradedByItsPublisher,
}

impl Display for HeldReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeldReason::BeingExecuted(path) => {
                write!(formatter, "{} is being executed", path.display())
            }
            HeldReason::NotMovedAside(programs) => Display::fmt(programs, formatter),
            HeldReason::ElevationDeclined => formatter
                .write_str("elevation declined; apply again and allow the elevation prompt"),
            HeldReason::ReportedInUse(reported) => write!(formatter, "in use: {reported}"),
            HeldReason::UpgradedByItsPublisher => {
                formatter.write_str("its publisher upgrades it rather than winget")
            }
        }
    }
}

#[derive(Debug)]
pub enum Replacement {
    Replaced,
    RemovedButCouldNotAdd {
        name: McpServerName,
        cause: anyhow::Error,
    },
}

// ADR 0006
pub trait ReadMachine {
    fn home_directory(&self) -> &Path;

    fn tool_directory(&self) -> &Path;

    fn superseded_images(&self) -> Vec<PathBuf>;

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
    ) -> Result<Option<WorkspaceReading>, WorkspaceReadFailure>;

    // ADR 0040
    fn read_cargo_workspace_at(
        &self,
        repository_path: &Path,
        revision: &Revision,
    ) -> Result<BTreeMap<CrateName, Fingerprint>, WorkspaceReadFailure>;

    fn resolve_commit(
        &self,
        repository_path: &Path,
        revision: &Revision,
    ) -> Result<(), WorkspaceReadFailure>;

    fn cargo_binaries_directory(&self) -> PathBuf;

    fn check_presence(&self, check: &PresenceCheck) -> Result<Option<Answer>, ProgramStartFailure>;

    fn clone_is_shallow(&self, clone_directory: &Path) -> Result<bool, CloneReadFailure>;

    /// The latest release a repository has published, or `None` where it has published none at
    /// all. A repository that could not be asked is an error rather than an empty answer.
    ///
    /// ```no_run
    /// # use dotfiles_configurator::{configuration::GitHubRepository, machine::ReadMachine};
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

    fn sign_in_standing(
        &self,
        gh: &Path,
        account: &estates::Account,
    ) -> Result<crate::prerequisite::SignInStanding, estates::TokenRefused>;

    fn signed_in_reach(
        &self,
        gh: &Path,
        account: &estates::Account,
    ) -> Result<Option<estates::Reached<estates::Read>>, estates::TokenRefused>;

    fn reading_client(
        &self,
        gh: &Path,
        reached: &estates::Reached<estates::Read>,
    ) -> Result<std::sync::Arc<octocrab::Octocrab>, String>;

    fn held_logins(&self, gh: &Path) -> Result<Vec<estates::Account>, estates::HeldUnread>;

    fn source_head_commit(
        &self,
        gh: &Path,
        repository: &GitHubRepository,
        reached: &estates::Reached<estates::Read>,
    ) -> impl std::future::Future<Output = Result<crate::configuration::GitCommit, HeadUnread>>;

    fn newest_published_crate(
        &self,
        crate_name: &CrateName,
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
    ) -> Result<Option<VariableValue>, RegistryReadFailure>;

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
    fn sign_in_anyone(
        &self,
        gh: &Path,
        within: std::time::Duration,
    ) -> Result<estates::Reached<estates::Read>, estates::AnyoneRefused>;

    fn sign_in(
        &self,
        gh: &Path,
        account: &estates::Account,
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
        clone: &crate::configuration::RepositoryClone,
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

    fn download_installer(
        &self,
        installer: &crate::configuration::Installer,
        release_asset: Option<&release_reading::ReleaseAsset>,
    ) -> impl std::future::Future<Output = Result<Downloaded<crate::configuration::Installer>>>;

    fn install_application(
        &self,
        downloaded: Downloaded<crate::configuration::Installer>,
    ) -> impl std::future::Future<Output = Result<Placement<PrivilegeRefusal>>>;

    // ADR 0042
    fn run_elevated(
        &self,
        batch: &ElevatedBatch<()>,
    ) -> impl std::future::Future<Output = Result<Elevation>>;

    // ADR 0016
    fn download_released_binary(
        &self,
        binary: &crate::configuration::ReleasedBinary,
        asset: &release_reading::ReleaseAsset,
    ) -> impl std::future::Future<Output = Result<Downloaded<crate::configuration::ReleasedBinary>>>;

    fn install_gh(
        &self,
        asset: &release_reading::ReleaseAsset,
        destination: &Path,
    ) -> impl std::future::Future<Output = Result<()>>;

    // ADR 0016
    fn install_released_binary(
        &self,
        downloaded: Downloaded<crate::configuration::ReleasedBinary>,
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

    fn write(
        &self,
        invocation: &WriteInvocation,
    ) -> impl std::future::Future<Output = Result<CommandOutput>>;

    fn attempt_write(
        &self,
        invocation: &WriteInvocation,
    ) -> impl std::future::Future<Output = Result<CommandOutput>>;

    fn write_displacing(
        &self,
        invocation: &DisplacingInvocation,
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

    // ADR 0033
    fn write_over_running_images(
        &self,
        invocation: &WriteInvocation,
    ) -> impl std::future::Future<Output = Result<Placement<HeldReason>>>;

    /// Runs both commands of one replacement, in the order the invocation gives them. A refusal
    /// of the second after the first has taken the name away is a `Replacement` rather than an
    /// error, because the machine has been changed and the caller has to say so.
    ///
    /// ```no_run
    /// # use dotfiles_configurator::machine::{Replacement, ReplacingInvocation, WriteMachine};
    /// # async fn register(
    /// #     machine: &impl WriteMachine,
    /// #     invocation: &ReplacingInvocation,
    /// # ) -> anyhow::Result<()> {
    /// match machine.replace(invocation).await? {
    ///     Replacement::Replaced => Ok(()),
    ///     Replacement::RemovedButCouldNotAdd { name, cause } => {
    ///         Err(cause.context(format!("nothing holds the name {name} now")))
    ///     }
    /// }
    /// # }
    /// ```
    fn replace(
        &self,
        invocation: &ReplacingInvocation,
    ) -> impl std::future::Future<Output = Result<Replacement>>;

    fn sweep_superseded_images(&self);

    fn run_declared_command(
        &self,
        shell: Shell,
        args: &[String],
    ) -> impl std::future::Future<Output = Result<CommandOutput>>;
}

#[cfg(test)]
mod tests;
