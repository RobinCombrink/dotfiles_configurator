use {
    crate::{
        dotnet_tool_version::DotnetToolVersion,
        estate::{OutsideTheRepository, WithinTheRepository},
        names::{
            ApplicationName, BinaryName, CrateVersion, DartPackageName, DotnetToolId,
            FlutterVersion, GitCommit, GitReferenceName, GitRemoteUrl, McpServerName, PackageName,
            PythonInterpreter, RepositoryName, RepositorySubdirectory, UvToolName, UvToolVersion,
            VariableName, VariableValue, WingetPackageId, WingetVersion,
        },
        package_currency::PackageCurrency,
        presence_check::PresenceCheck,
        requirement::{Requirement, Tool},
        version::Version,
    },
    github_owner::Owner,
    machine_manifest_document::{Host, MachineManifest, RepositoriesRoot},
    schemars::JsonSchema,
    serde::{Deserialize, Serialize},
    std::{
        collections::BTreeMap,
        fmt::Display,
        num::{NonZeroU32, NonZeroUsize},
        path::{Path, PathBuf},
    },
    strum::EnumDiscriminants,
    url::Url,
};

// ADR 0004
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq, EnumDiscriminants)]
#[schemars(
    description = "One declared fact about a machine, whose actual state can be read and whose \
                   drift can be\n\
                   closed."
)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[strum_discriminants(name(ResourceKind), derive(PartialOrd, Ord, Hash))]
pub enum Resource {
    Repository(RepositoryClone),
    Application(Application),
    Package(Package),
    EnvironmentVariable(EnvironmentVariable),
    Symlink(Symlink),
    DirectoryLinks(DirectoryLinks),
    Registration(Registration),
    Command(Command),
}

impl Display for ResourceKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            ResourceKind::Repository => "repository",
            ResourceKind::Application => "application",
            ResourceKind::Package => "package",
            ResourceKind::EnvironmentVariable => "environment variable",
            ResourceKind::Symlink => "symlink",
            ResourceKind::DirectoryLinks => "directory links",
            ResourceKind::Registration => "registration",
            ResourceKind::Command => "command",
        };
        formatter.write_str(name)
    }
}

impl Resource {
    pub fn repository_named(&self) -> Option<&GitHubRepository> {
        match self {
            Resource::Repository(clone) => Some(&clone.repository),
            Resource::Symlink(symlink) => symlink.source.declared_repository(),
            Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(
                SearchPathEntry {
                    directory: SearchPathDirectory::Repository { repository, .. },
                },
            )) => Some(repository),
            Resource::Application(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_)
            | Resource::Command(_) => None,
        }
    }

    pub fn kind(&self) -> ResourceKind {
        ResourceKind::from(self)
    }

    pub fn name(&self) -> String {
        match self {
            Resource::Repository(clone) => clone.repository.to_string(),
            Resource::Application(application) => application.to_string(),
            Resource::Package(Package::Winget(package)) => package.id.to_string(),
            Resource::Package(Package::Cargo(package)) => package.crate_name.to_string(),
            Resource::Package(Package::UvTool(package)) => package.name.to_string(),
            Resource::Package(Package::Dart(package)) => package.name.to_string(),
            Resource::Package(Package::DotnetTool(package)) => package.id.to_string(),
            Resource::Package(Package::Fvm(_)) => FLUTTER_SDK.to_owned(),
            Resource::EnvironmentVariable(EnvironmentVariable::Variable(variable)) => {
                variable.name.to_string()
            }
            Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(entry)) => {
                entry.directory.to_string()
            }
            Resource::Symlink(symlink) => symlink.link_path.display().to_string(),
            Resource::DirectoryLinks(links) => links.link_directory.display().to_string(),
            Resource::Registration(Registration::ClaudeMcpServer(server)) => {
                server.name.to_string()
            }
            Resource::Registration(Registration::MachineManifest(_)) => {
                "machine manifest".to_owned()
            }
            Resource::Command(command) => command.rendered(),
        }
    }

    pub fn can_be_read_back(&self) -> bool {
        match self {
            Resource::Command(command) => command.presence_check.is_some(),
            Resource::Repository(_)
            | Resource::Application(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_) => true,
        }
    }

    pub fn tool_requirements(&self) -> Vec<Requirement> {
        match self {
            Resource::Repository(_) => Vec::new(),
            Resource::Application(Application::Installer(installer)) => {
                installer.presence_check.requirement().into_iter().collect()
            }
            Resource::Application(Application::ReleasedBinary(_)) => Vec::new(),
            Resource::Package(Package::Winget(_)) => vec![Requirement::Tool(Tool::Winget)],
            Resource::Package(Package::UvTool(_)) => vec![Requirement::Tool(Tool::Uv)],
            Resource::Package(Package::Dart(_)) => vec![
                Requirement::Tool(Tool::Dart),
                Requirement::Tool(Tool::Git),
                Requirement::DartBinariesOnSearchPath,
            ],
            Resource::Package(Package::Cargo(_)) => vec![Requirement::Tool(Tool::Cargo)],
            Resource::Package(Package::DotnetTool(_)) => vec![Requirement::Tool(Tool::Dotnet)],
            Resource::Package(Package::Fvm(_)) => {
                vec![Requirement::Tool(Tool::Fvm), Requirement::Tool(Tool::Git)]
            }
            Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(Registration::MachineManifest(_)) => Vec::new(),
            Resource::Registration(Registration::ClaudeMcpServer(_)) => {
                vec![Requirement::Tool(Tool::Claude)]
            }
            Resource::Command(command) => command
                .presence_check
                .as_ref()
                .and_then(PresenceCheck::requirement)
                .into_iter()
                .chain(command.shell.requirement())
                .collect(),
        }
    }
}

impl Display for Resource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Resource::Repository(clone) => write!(formatter, "repository {clone}"),
            Resource::Application(application) => write!(formatter, "application {application}"),
            Resource::Package(package) => write!(formatter, "package {package}"),
            Resource::EnvironmentVariable(variable) => write!(formatter, "{variable}"),
            Resource::Symlink(symlink) => write!(
                formatter,
                "symlink {} -> {}",
                symlink.link_path.display(),
                symlink.source
            ),
            Resource::DirectoryLinks(links) => write!(formatter, "directory links {links}"),
            Resource::Registration(registration) => {
                write!(formatter, "registration {registration}")
            }
            Resource::Command(command) => write!(formatter, "command {}", command.rendered()),
        }
    }
}

#[derive(
    Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[schemars(
    description = "A repository on GitHub, named by the owner it belongs to and its own name."
)]
#[serde(deny_unknown_fields)]
pub struct GitHubRepository {
    pub owner: Owner,
    pub repository: RepositoryName,
}

impl GitHubRepository {
    /// ```
    /// # use configuration::{GitHubRepository, RepositoryName};
    /// # use github_owner::Owner;
    /// let repository = GitHubRepository {
    ///     owner: Owner::try_from("Alice").expect("an owner"),
    ///     repository: RepositoryName::from("dotfiles"),
    /// };
    ///
    /// assert_eq!(repository.url(), "https://github.com/Alice/dotfiles");
    /// ```
    pub fn url(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.repository)
    }

    /// ```
    /// # use configuration::{GitHubRepository, RepositoryName};
    /// # use github_owner::Owner;
    /// let repository = GitHubRepository {
    ///     owner: Owner::try_from("Alice").expect("an owner"),
    ///     repository: RepositoryName::from("dotfiles"),
    /// };
    ///
    /// assert!(repository.is_at_url_path("/alice/Dotfiles.git/"));
    /// assert!(!repository.is_at_url_path("/Mallory/dotfiles"));
    /// ```
    pub fn is_at_url_path(&self, path: &str) -> bool {
        let path = path.trim_matches('/');
        let named = path.strip_suffix(".git").unwrap_or(path);
        named.eq_ignore_ascii_case(&self.to_string())
    }

    /// ```
    /// # use configuration::{GitHubRepository, RepositoryName};
    /// # use github_owner::Owner;
    /// let repository = GitHubRepository {
    ///     owner: Owner::try_from("Alice").expect("an owner"),
    ///     repository: RepositoryName::from("dotfiles"),
    /// };
    ///
    /// assert_eq!(
    ///     repository.path_named("estates/personal/estate.json"),
    ///     "Alice/dotfiles/estates/personal/estate.json"
    /// );
    /// ```
    pub fn path_named(&self, within: &str) -> String {
        format!("{self}/{within}")
    }
}

impl Display for GitHubRepository {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}/{}", self.owner, self.repository)
    }
}

// ADR 0038
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "A clone of a repository on GitHub, holding its whole history unless it \
                   declares a depth."
)]
#[serde(from = "DeclaredClone")]
pub struct RepositoryClone {
    #[serde(flatten)]
    pub repository: GitHubRepository,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<CloneDepth>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DeclaredClone {
    owner: Owner,
    repository: RepositoryName,
    #[serde(default)]
    #[schemars(
        description = "How many commits of history the clone holds, counted back from the tip. \
                       Absent, the clone holds all of it, and a clone already made shallow is \
                       deepened."
    )]
    depth: Option<CloneDepth>,
}

impl From<DeclaredClone> for RepositoryClone {
    fn from(declared: DeclaredClone) -> Self {
        Self {
            repository: GitHubRepository {
                owner: declared.owner,
                repository: declared.repository,
            },
            depth: declared.depth,
        }
    }
}

impl RepositoryClone {
    pub fn holds_whole_history(&self) -> bool {
        self.depth.is_none()
    }
}

impl From<GitHubRepository> for RepositoryClone {
    fn from(repository: GitHubRepository) -> Self {
        Self {
            repository,
            depth: None,
        }
    }
}

impl Display for RepositoryClone {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.repository, formatter)?;
        if let Some(depth) = self.depth {
            write!(formatter, " at depth {depth}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(transparent)]
#[repr(transparent)]
pub struct CloneDepth(NonZeroU32);

impl From<NonZeroU32> for CloneDepth {
    fn from(commits: NonZeroU32) -> Self {
        Self(commits)
    }
}

impl CloneDepth {
    pub fn commits(self) -> NonZeroU32 {
        self.0
    }
}

impl Display for CloneDepth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, formatter)
    }
}

// ADR 0016
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Application {
    Installer(Installer),
    ReleasedBinary(ReleasedBinary),
}

impl Display for Application {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Application::Installer(installer) => Display::fmt(&installer.name, formatter),
            Application::ReleasedBinary(binary) => {
                Display::fmt(&binary.installed_name(), formatter)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Installer {
    pub name: ApplicationName,
    pub source: ApplicationSource,
    pub presence_check: PresenceCheck,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReleasedBinary {
    pub repository: GitHubRepository,
    pub asset: AssetPattern,
    pub entry: ArchiveEntry,
    #[serde(default = "ReleasedBinary::default_version_arguments")]
    pub version_arguments: Vec<String>,
    pub version_word: VersionWord,
}

impl ReleasedBinary {
    pub fn default_version_arguments() -> Vec<String> {
        vec!["--version".to_owned()]
    }

    pub fn installed_name(&self) -> BinaryName {
        self.entry.installed_name()
    }

    pub fn path_within(&self, binaries_directory: &Path) -> PathBuf {
        binaries_directory.join(self.installed_name().file_name())
    }

    pub fn version_invocation(&self) -> VersionInvocation {
        VersionInvocation {
            binary: self.installed_name(),
            arguments: self.version_arguments.clone(),
        }
    }

    pub fn reported_version(&self, output: &str) -> Result<Version, UnreportedVersion> {
        let word = self
            .version_word
            .select(output)
            .ok_or_else(|| UnreportedVersion::NoWord {
                invocation: self.version_invocation(),
                word: self.version_word,
            })?;

        Version::try_from(word).map_err(|_| UnreportedVersion::NotAVersion {
            invocation: self.version_invocation(),
            word: self.version_word,
            printed: word.to_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInvocation {
    pub binary: BinaryName,
    pub arguments: Vec<String>,
}

impl Display for VersionInvocation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.binary, formatter)?;
        for argument in &self.arguments {
            write!(formatter, " {argument}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnreportedVersion {
    NoWord {
        invocation: VersionInvocation,
        word: VersionWord,
    },
    NotAVersion {
        invocation: VersionInvocation,
        word: VersionWord,
        printed: String,
    },
}

impl Display for UnreportedVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UnreportedVersion::NoWord { invocation, word } => write!(
                formatter,
                "`{invocation}` printed no {word} word to read a version from"
            ),
            UnreportedVersion::NotAVersion {
                invocation,
                word,
                printed,
            } => write!(
                formatter,
                "the {word} word `{invocation}` printed is {printed:?}, which is not a version"
            ),
        }
    }
}

/// ```
/// use configuration::ArchiveEntry;
///
/// let nested = ArchiveEntry::try_from("bin/rg.exe".to_owned()).unwrap();
///
/// assert_eq!(nested.installed_name().file_name(), "rg.exe");
/// assert!(ArchiveEntry::try_from("bin/".to_owned()).is_err());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct ArchiveEntry {
    path: String,
    installed: BinaryName,
}

impl ArchiveEntry {
    pub fn installed_name(&self) -> BinaryName {
        self.installed.clone()
    }
}

fn own_name(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((_, own_name)) => own_name,
        None => path,
    }
}

impl TryFrom<String> for ArchiveEntry {
    type Error = String;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        let own_name = own_name(&path);
        let stem = own_name
            .strip_suffix(std::env::consts::EXE_SUFFIX)
            .unwrap_or(own_name);
        match BinaryName::try_from(stem) {
            Ok(installed) => Ok(Self { path, installed }),
            Err(refusal) => Err(format!(
                "{path:?} names no file inside the archive to install: {refusal}"
            )),
        }
    }
}

impl From<ArchiveEntry> for String {
    fn from(entry: ArchiveEntry) -> Self {
        entry.path
    }
}

impl Display for ArchiveEntry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.path)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(transparent)]
#[repr(transparent)]
pub struct VersionWord(NonZeroUsize);

impl VersionWord {
    /// ```
    /// use {configuration::VersionWord, std::num::NonZeroUsize};
    ///
    /// let third = VersionWord::from(NonZeroUsize::new(3).unwrap());
    ///
    /// assert_eq!(third.select("gh version 2.80.0 (2025-09-23)"), Some("2.80.0"));
    /// assert_eq!(third.select("ripgrep 15.1.0"), None);
    /// assert_eq!(third.select("build source=binaryRelease, version=0.64.0,"), Some("0.64.0"));
    /// ```
    pub fn select<'output>(&self, output: &'output str) -> Option<&'output str> {
        let word = output.split_whitespace().nth(self.0.get() - 1)?;
        let undecorated = word.trim_end_matches(',');

        match undecorated.split_once('=') {
            Some((_, value)) => Some(value),
            None => Some(undecorated),
        }
    }
}

impl From<NonZeroUsize> for VersionWord {
    fn from(position: NonZeroUsize) -> Self {
        Self(position)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrdinalSuffix {
    St,
    Nd,
    Rd,
    Th,
}

impl VersionWord {
    pub fn ordinal_suffix(&self) -> OrdinalSuffix {
        match (self.0.get() % 10, self.0.get() % 100) {
            (_, 11..=13) => OrdinalSuffix::Th,
            (1, _) => OrdinalSuffix::St,
            (2, _) => OrdinalSuffix::Nd,
            (3, _) => OrdinalSuffix::Rd,
            _ => OrdinalSuffix::Th,
        }
    }
}

impl Display for OrdinalSuffix {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            OrdinalSuffix::St => "st",
            OrdinalSuffix::Nd => "nd",
            OrdinalSuffix::Rd => "rd",
            OrdinalSuffix::Th => "th",
        })
    }
}

impl Display for VersionWord {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}{}", self.0, self.ordinal_suffix())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum ApplicationSource {
    #[schemars(description = "An installer downloaded straight from a URL.")]
    Uri {
        uri: Url,
        installer_file_name: String,
    },
    #[schemars(
        description = "An installer downloaded from the latest release of a GitHub repository."
    )]
    GitHubRelease {
        owner: Owner,
        repository: RepositoryName,
        asset: AssetPattern,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(description = "How the wanted asset is picked out of a release's assets.")]
#[serde(
    tag = "match",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum AssetPattern {
    Exact(String),
    Contains(String),
    EndsWith(String),
}

impl Display for AssetPattern {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssetPattern::Exact(exact) => write!(formatter, "the asset named {exact:?}"),
            AssetPattern::Contains(fragment) => {
                write!(formatter, "an asset holding {fragment:?}")
            }
            AssetPattern::EndsWith(suffix) => write!(formatter, "an asset ending in {suffix:?}"),
        }
    }
}

impl AssetPattern {
    pub fn matches(&self, asset_name: &str) -> bool {
        match self {
            AssetPattern::Exact(exact) => asset_name == exact,
            AssetPattern::Contains(fragment) => asset_name.contains(fragment),
            AssetPattern::EndsWith(suffix) => asset_name.ends_with(suffix),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "A resource whose installation is owned by a package manager, which is \
                   consequently also what\n\
                   can be asked whether it is installed. Which manager owns it is part of what \
                   the resource is,\n\
                   so it is the variant rather than a field."
)]
#[serde(tag = "manager", rename_all = "snake_case")]
pub enum Package {
    Winget(WingetPackage),
    Cargo(CargoPackage),
    UvTool(UvToolPackage),
    Dart(DartPackage),
    DotnetTool(DotnetToolPackage),
    // ADR 0061
    Fvm(FlutterSdkPackage),
}

impl Display for Package {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Package::Winget(package) => write!(formatter, "winget {}", package.id),
            Package::Cargo(package) => write!(formatter, "cargo {}", package.crate_name),
            Package::UvTool(package) => write!(formatter, "uv tool {}", package.name),
            Package::Dart(package) => write!(formatter, "dart {}", package.name),
            Package::DotnetTool(package) => write!(formatter, "dotnet tool {}", package.id),
            Package::Fvm(_) => write!(formatter, "fvm {FLUTTER_SDK}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WingetPackage {
    pub id: WingetPackageId,
    #[serde(default, skip_serializing_if = "PackageCurrency::is_latest")]
    #[schemars(
        description = "The one version winget keeps the package at, newer and older versions \
                       alike being drift. Absent, the package is kept at the newest version \
                       winget offers."
    )]
    pub version: PackageCurrency<WingetVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "A Python package uv installs as a tool in an environment of its own, kept at \
                   the newest\n\
                   version that resolves unless it declares one version."
)]
#[serde(deny_unknown_fields)]
pub struct UvToolPackage {
    pub name: UvToolName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<PythonInterpreter>,
    #[serde(default, skip_serializing_if = "PackageCurrency::is_latest")]
    #[schemars(
        description = "The one version uv keeps the tool at. Absent, the tool is kept at the \
                       newest version that resolves."
    )]
    pub version: PackageCurrency<UvToolVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "A .NET global tool dotnet installs from NuGet, kept at the newest version \
                   NuGet publishes\n\
                   unless it declares one version."
)]
#[serde(deny_unknown_fields)]
pub struct DotnetToolPackage {
    pub id: DotnetToolId,
    #[serde(default, skip_serializing_if = "PackageCurrency::is_latest")]
    #[schemars(
        description = "The one version dotnet keeps the tool at, newer and older versions alike \
                       being drift. Absent, the tool is kept at the newest version NuGet \
                       publishes."
    )]
    pub version: PackageCurrency<DotnetToolVersion>,
}

const FLUTTER_SDK: &str = "Flutter SDK";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "The Flutter SDK this machine uses, installed by fvm and made its global \
                   version, and kept\n\
                   at the newest stable release unless it declares one version."
)]
#[serde(deny_unknown_fields)]
pub struct FlutterSdkPackage {
    #[serde(default, skip_serializing_if = "PackageCurrency::is_latest")]
    #[schemars(
        description = "The one release fvm keeps in use, newer and older releases alike being \
                       drift. Absent, the newest stable release fvm lists is kept in use."
    )]
    pub version: PackageCurrency<FlutterVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "A Dart command-line package dart install builds from a directory of a git \
                   repository into a bundle of its own."
)]
#[serde(deny_unknown_fields)]
pub struct DartPackage {
    pub name: DartPackageName,
    pub source: DartSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum DartSource {
    Git {
        url: GitRemoteUrl,
        path: RepositorySubdirectory,
        #[serde(rename = "ref")]
        reference: DartReference,
    },
}

/// What a Dart package tracks: a branch or tag whose commit moves, or exactly one commit.
///
/// ```
/// # use configuration::{DartReference, GitCommit, GitReferenceName};
/// let pinned: DartReference =
///     serde_json::from_str(r#""3bd27908c1a2b3c4d5e6f708192a3b4c5d6e7f80""#).unwrap();
/// let tracking: DartReference = serde_json::from_str(r#""main""#).unwrap();
///
/// assert_eq!(
///     pinned,
///     DartReference::Exactly(
///         GitCommit::try_from("3bd27908c1a2b3c4d5e6f708192a3b4c5d6e7f80").unwrap()
///     )
/// );
/// assert_eq!(tracking, DartReference::Tracking(GitReferenceName::from("main")));
/// assert_eq!(
///     DartReference::from("3BD27908C1A2B3C4D5E6F708192A3B4C5D6E7F80"),
///     pinned
/// );
/// assert_eq!(
///     DartReference::from("Release-1"),
///     DartReference::Tracking(GitReferenceName::from("Release-1"))
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DartReference {
    Tracking(GitReferenceName),
    Exactly(GitCommit),
}

impl Display for DartReference {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DartReference::Tracking(name) => Display::fmt(name, formatter),
            DartReference::Exactly(commit) => Display::fmt(commit, formatter),
        }
    }
}

impl From<&str> for DartReference {
    fn from(spelled: &str) -> Self {
        match GitCommit::try_from(spelled.to_ascii_lowercase()) {
            Ok(commit) => DartReference::Exactly(commit),
            Err(_) => DartReference::Tracking(GitReferenceName::from(spelled)),
        }
    }
}

impl Serialize for DartReference {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for DartReference {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let spelled = String::deserialize(deserializer)?;
        Ok(DartReference::from(spelled.as_str()))
    }
}

impl JsonSchema for DartReference {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "DartReference".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::DartReference").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "description": "A branch or tag the package is kept at the head of, or a full \
                            40-character commit hash it is kept at exactly.",
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CargoPackage {
    pub crate_name: PackageName,
    pub source: CargoSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum CargoSource {
    Registry {
        #[serde(default, skip_serializing_if = "PackageCurrency::is_latest")]
        #[schemars(
            description = "The one version the crate is installed at. Absent, the crate is kept \
                           at the newest version crates.io publishes."
        )]
        version: PackageCurrency<CrateVersion>,
    },
    Path {
        path: PathBuf,
    },
}

// ADR 0017
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum EnvironmentVariable {
    Variable(Variable),
    SearchPathEntry(SearchPathEntry),
}

impl Display for EnvironmentVariable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EnvironmentVariable::Variable(variable) => {
                write!(formatter, "environment variable {variable}")
            }
            EnvironmentVariable::SearchPathEntry(entry) => {
                write!(formatter, "search path entry {}", entry.directory)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub name: VariableName,
    pub value: VariableValue,
}

impl Display for Variable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}={}", self.name, self.value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SearchPathEntry {
    pub directory: SearchPathDirectory,
}

// ADR 0025
#[derive(
    Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[serde(tag = "in", rename_all = "snake_case", deny_unknown_fields)]
pub enum SearchPathDirectory {
    // ADR 0019
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    ToolBinaries,
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    Prerequisites,
    Repository {
        repository: GitHubRepository,
        path: PathBuf,
    },
    Home {
        path: PathBuf,
    },
}

impl Display for SearchPathDirectory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchPathDirectory::ToolBinaries => {
                formatter.write_str("the directory this program installs binaries into")
            }
            SearchPathDirectory::Prerequisites => {
                formatter.write_str("the directory this program installs its prerequisites into")
            }
            SearchPathDirectory::Repository { repository, path } => {
                write!(formatter, "{} in {repository}", path.display())
            }
            SearchPathDirectory::Home { path } => write!(formatter, "{}", path.display()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "DeclaredSymlink", into = "DeclaredSymlink")]
pub struct Symlink {
    pub source: LinkSource,
    pub link_path: PathBuf,
}

// ADR 0048
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkSource {
    DotfilesRepository(PathBuf),
    DeclaredRepository(PathInRepository),
}

impl LinkSource {
    pub fn declared_repository(&self) -> Option<&GitHubRepository> {
        match self {
            LinkSource::DotfilesRepository(_) => None,
            LinkSource::DeclaredRepository(within) => Some(&within.repository),
        }
    }
}

impl Display for LinkSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkSource::DotfilesRepository(source_path) => {
                Display::fmt(&source_path.display(), formatter)
            }
            LinkSource::DeclaredRepository(within) => Display::fmt(within, formatter),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "A path within a repository the same configuration declares, linked from that \
                   repository's clone."
)]
#[serde(deny_unknown_fields)]
pub struct PathInRepository {
    pub repository: GitHubRepository,
    #[schemars(
        with = "String",
        description = "Path within the repository, relative to its root and never climbing out \
                       of it through `..`."
    )]
    pub path: WithinTheRepository,
}

impl Display for PathInRepository {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} in {}", self.path, self.repository)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredSymlink {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<PathInRepository>,
    link_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsourcedLink {
    TwoSources(PathBuf),
    NoSource(PathBuf),
}

impl Display for UnsourcedLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UnsourcedLink::TwoSources(link_path) => write!(
                formatter,
                "the link at {} declares both `source_path` and `source`, and a link has one \
                 source",
                link_path.display()
            ),
            UnsourcedLink::NoSource(link_path) => write!(
                formatter,
                "the link at {} declares no source: `source_path` names a path in the dotfiles \
                 repository, and `source` a path in a repository the configuration declares",
                link_path.display()
            ),
        }
    }
}

impl TryFrom<DeclaredSymlink> for Symlink {
    type Error = UnsourcedLink;

    fn try_from(declared: DeclaredSymlink) -> Result<Self, Self::Error> {
        let source = match (declared.source_path, declared.source) {
            (Some(source_path), None) => LinkSource::DotfilesRepository(source_path),
            (None, Some(within)) => LinkSource::DeclaredRepository(within),
            (Some(_), Some(_)) => return Err(UnsourcedLink::TwoSources(declared.link_path)),
            (None, None) => return Err(UnsourcedLink::NoSource(declared.link_path)),
        };
        Ok(Self {
            source,
            link_path: declared.link_path,
        })
    }
}

impl From<Symlink> for DeclaredSymlink {
    fn from(symlink: Symlink) -> Self {
        let (source_path, source) = match symlink.source {
            LinkSource::DotfilesRepository(source_path) => (Some(source_path), None),
            LinkSource::DeclaredRepository(within) => (None, Some(within)),
        };
        Self {
            source_path,
            source,
            link_path: symlink.link_path,
        }
    }
}

impl JsonSchema for Symlink {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Symlink".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::Symlink").into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let in_a_declared_repository = generator.subschema_for::<PathInRepository>();
        schemars::json_schema!({
            "description": "A configuration file or directory owned by a repository and linked \
                            into place on the machine, rather than copied. Its source is either \
                            `source_path` in the dotfiles repository or `source` in a repository \
                            the same configuration declares, never both.",
            "type": "object",
            "properties": {
                "source_path": {
                    "description": "Path within the dotfiles repository that the link points at.",
                    "type": "string",
                },
                "source": in_a_declared_repository,
                "link_path": {
                    "description": "Path of the link itself, resolved against the home directory \
                                    unless it is absolute.",
                    "type": "string",
                },
            },
            "required": ["link_path"],
            "oneOf": [
                { "required": ["source_path"] },
                { "required": ["source"] },
            ],
        })
    }
}

// ADR 0063
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "One link for each folder of a directory in the dotfiles repository that holds \
                   a marker, each made in one directory on the machine under the folder's own \
                   name. Which folders those are is read from the directory on every run."
)]
#[serde(deny_unknown_fields)]
pub struct DirectoryLinks {
    #[schemars(
        with = "String",
        description = "Path within the dotfiles repository of the directory whose folders are \
                       linked, never climbing out of it through `..`."
    )]
    pub source_directory: WithinTheRepository,
    #[schemars(
        description = "Path of the directory the links are made in, resolved against the home \
                       directory unless it is absolute."
    )]
    pub link_directory: PathBuf,
    #[schemars(
        with = "String",
        description = "Path within a folder that the folder must hold to be linked. A folder \
                       without it is not linked, and a link to one is removed."
    )]
    pub marker: Marker,
}

impl DirectoryLinks {
    pub fn link_to(&self, folder: &Path) -> Symlink {
        Symlink {
            source: LinkSource::DotfilesRepository(self.source_directory.as_path().join(folder)),
            link_path: self.link_directory.join(folder),
        }
    }
}

impl Display for DirectoryLinks {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} -> each folder of {} holding {}",
            self.link_directory.display(),
            self.source_directory,
            self.marker
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "PathBuf", into = "String")]
pub struct Marker(WithinTheRepository);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarksNothing {
    Empty,
    Outside(OutsideTheRepository),
}

impl Display for MarksNothing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MarksNothing::Empty => formatter.write_str(
                "an empty marker is held by every folder, and a marker names what only the \
                 folders to link hold",
            ),
            MarksNothing::Outside(outside) => Display::fmt(outside, formatter),
        }
    }
}

impl TryFrom<PathBuf> for Marker {
    type Error = MarksNothing;

    fn try_from(path: PathBuf) -> Result<Self, Self::Error> {
        let within = WithinTheRepository::try_from(path).map_err(MarksNothing::Outside)?;
        if within.as_path().as_os_str().is_empty() {
            return Err(MarksNothing::Empty);
        }
        Ok(Self(within))
    }
}

impl From<Marker> for String {
    fn from(marker: Marker) -> Self {
        marker.to_string()
    }
}

impl Display for Marker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, formatter)
    }
}

impl Marker {
    pub fn as_path(&self) -> &Path {
        self.0.as_path()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(description = "A record this machine holds in another tool's configuration.")]
#[serde(tag = "registry", rename_all = "snake_case")]
pub enum Registration {
    ClaudeMcpServer(ClaudeMcpServer),
    // ADR 0030
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    MachineManifest(RenderedManifest),
}

impl Display for Registration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Registration::ClaudeMcpServer(server) => {
                write!(formatter, "claude mcp server {}", server.name)
            }
            Registration::MachineManifest(manifest) => Display::fmt(manifest, formatter),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ClaudeMcpServer {
    pub name: McpServerName,
    pub scope: McpScope,
    pub command: String,
    #[serde(default, rename = "args")]
    pub arguments: Vec<String>,
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedManifest {
    document: String,
    host: Host,
    repositories_root: RepositoriesRoot,
}

impl TryFrom<MachineManifest> for RenderedManifest {
    type Error = serde_json::Error;

    fn try_from(manifest: MachineManifest) -> Result<Self, Self::Error> {
        Ok(Self {
            document: serde_json::to_string_pretty(&manifest)?,
            host: manifest.labels.host,
            repositories_root: manifest.repositories_root,
        })
    }
}

impl RenderedManifest {
    pub fn document(&self) -> &str {
        &self.document
    }

    pub fn host(&self) -> Host {
        self.host
    }
}

impl Display for RenderedManifest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "machine manifest naming {}",
            self.repositories_root.as_path().display()
        )
    }
}

impl Serialize for RenderedManifest {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serde_json::from_str::<serde_json::Value>(&self.document)
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum McpScope {
    User,
    Project,
    Local,
}

impl McpScope {
    pub fn as_argument(&self) -> &'static str {
        match self {
            McpScope::User => "user",
            McpScope::Project => "project",
            McpScope::Local => "local",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(
    description = "An arbitrary shell invocation, and the resource kind of last resort. A command \
                   claims no\n\
                   machine fact and so has no identity; one without a presence check has drift on \
                   every run."
)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub shell: Shell,
    #[serde(rename = "args")]
    pub arguments: Vec<String>,
    #[serde(default)]
    pub presence_check: Option<PresenceCheck>,
}

impl Command {
    pub fn rendered(&self) -> String {
        self.arguments.join(" ")
    }

    pub fn shell_command(&self) -> ShellCommand<'_> {
        ShellCommand {
            shell: self.shell,
            arguments: &self.arguments,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellCommand<'declared> {
    pub shell: Shell,
    pub arguments: &'declared [String],
}

// `PowerShell` shares the enum's ending because that is the shell's name; shortening it to
// satisfy the lint would name the variant after nothing anyone runs.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Shell {
    Bash,
    CommandPrompt,
    PowerShell,
    Wsl,
}

impl Shell {
    pub fn tool(self) -> Option<Tool> {
        match self {
            Shell::Bash => Some(Tool::Bash),
            Shell::PowerShell => Some(Tool::PowerShell),
            Shell::Wsl => Some(Tool::Wsl),
            Shell::CommandPrompt => None,
        }
    }

    pub(crate) fn requirement(self) -> Option<Requirement> {
        self.tool().map(Requirement::Tool)
    }

    pub fn program(self) -> &'static str {
        self.tool().map_or("cmd", |tool| tool.program())
    }
}

#[cfg(test)]
#[path = "resource/tests.rs"]
mod tests;
