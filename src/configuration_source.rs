use {
    crate::{
        desired_state::{
            DesiredState, EstateRoots, Irreconcilable, ResolvedConfiguration, Unplaced,
        },
        github,
        machine::SourceHead,
        pinned_source::{Pin, PinnedSource},
    },
    anyhow::{Result, anyhow},
    configuration::{
        Configuration, ConfigurationName, EstateConflict, EstateDeclaration, EstateFileName,
        GitHubRepository, Labels, MachineManifest, Migration, Notice, ReadConfiguration,
        ReadEstate, Reading, RecordedSource, RenderedManifest, RepositoryName,
        SlotsPerBankUnsettled, Unreadable, parse_configuration, resolve_estates,
        resolve_slots_per_bank,
    },
    estates::lexically_normalised,
    github_owner::{NotAnOwner, Owner},
    machine_manifest_document::RepositoriesRoot,
    octocrab::models::repos::Content,
    std::{
        fmt::{Display, Formatter},
        fs, io,
        path::{Path, PathBuf},
    },
};

pub trait WriteSource {
    fn rewrite(&self, migration: &Migration) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigurationSource {
    LocalDirectory(AbsoluteDirectory),
    GitHubRepository {
        repository: GitHubRepository,
        directory: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct AbsoluteDirectory(PathBuf);

impl AbsoluteDirectory {
    pub fn of(path: PathBuf) -> Option<Self> {
        match path.is_absolute() {
            true => Some(Self(lexically_normalised(&path))),
            false => None,
        }
    }

    pub fn resolve(&self, path: &Path) -> Option<Self> {
        Self::of(self.0.join(path))
    }

    pub(crate) fn enclosing_checkout(&self) -> Option<Self> {
        self.0
            .ancestors()
            .find(|ancestor| ancestor.join(".git").exists())
            .map(|checkout| Self(checkout.to_path_buf()))
    }
}

impl AsRef<Path> for AbsoluteDirectory {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotASource {
    #[error("{0:?} names no source kind; {EXPECTED_SOURCE}")]
    NoKind(String),
    #[error("{0:?} is not a source kind; {EXPECTED_SOURCE}")]
    UnknownKind(String),
    #[error("{0:?} names no directory; {EXPECTED_SOURCE}")]
    NoDirectory(String),
    #[error("{value:?} names no owner: {refused}; {EXPECTED_SOURCE}")]
    NoOwner { value: String, refused: NotAnOwner },
    #[error(
        "{value:?} names a directory relative to a drive rather than to {}; name it in full",
        working_directory.as_ref().display()
    )]
    RelativeToADrive {
        value: String,
        working_directory: AbsoluteDirectory,
    },
    #[error("{0:?} was recorded without its directory in full")]
    RecordedWithoutItsDirectoryInFull(String),
}

impl ConfigurationSource {
    pub fn named(value: &str, working_directory: &AbsoluteDirectory) -> Result<Self, NotASource> {
        Self::parsed(value, |directory| {
            working_directory
                .resolve(Path::new(directory))
                .ok_or_else(|| NotASource::RelativeToADrive {
                    value: value.to_owned(),
                    working_directory: working_directory.clone(),
                })
        })
    }

    pub fn of_recorded(recorded: &RecordedSource) -> Result<Self, NotASource> {
        let value = recorded.as_written();
        Self::parsed(value, |directory| {
            AbsoluteDirectory::of(PathBuf::from(directory))
                .ok_or_else(|| NotASource::RecordedWithoutItsDirectoryInFull(value.to_owned()))
        })
    }

    fn parsed(
        value: &str,
        local_directory: impl FnOnce(&str) -> Result<AbsoluteDirectory, NotASource>,
    ) -> Result<Self, NotASource> {
        let (kind, rest) = value
            .split_once(':')
            .ok_or_else(|| NotASource::NoKind(value.to_owned()))?;

        match kind {
            "local" => local_directory(rest).map(ConfigurationSource::LocalDirectory),
            "github" => {
                let mut segments = rest.splitn(3, '/');
                let (Some(owner), Some(repository), Some(directory)) =
                    (segments.next(), segments.next(), segments.next())
                else {
                    return Err(NotASource::NoDirectory(value.to_owned()));
                };
                let owner = Owner::try_from(owner).map_err(|refused| NotASource::NoOwner {
                    value: value.to_owned(),
                    refused,
                })?;

                Ok(ConfigurationSource::GitHubRepository {
                    repository: GitHubRepository {
                        owner,
                        repository: RepositoryName::from(repository),
                    },
                    directory: directory.to_owned(),
                })
            }
            other => Err(NotASource::UnknownKind(other.to_owned())),
        }
    }
}

pub const DEFAULT_SOURCE: &str = "github:RobinCombrink/dotfiles/config";

const EXPECTED_SOURCE: &str = "expected `local:<directory>` or `github:<owner>/<repo>/<directory>`";

const CONFIGURATION_SUFFIX: &str = ".dotconfig.json";

#[derive(Debug)]
struct ParsedConfiguration {
    name: ConfigurationName,
    reading: Reading,
    written: Written,
}

#[derive(Debug)]
enum Written {
    Locally { path: PathBuf, read: String },
    OnGitHub,
}

#[derive(Debug)]
struct LoadedConfiguration {
    name: ConfigurationName,
    configuration: Configuration,
    estate: Option<ReadEstate>,
    pending: Pending,
}

#[derive(Debug)]
enum Pending {
    Nothing,
    Rewriting(Migration),
    Announcing(Notice),
}

fn is_configuration_file(path: &str) -> bool {
    path.ends_with(CONFIGURATION_SUFFIX)
}

pub async fn load_desired_state(
    sources: &[PinnedSource],
    labels: Labels,
    repositories_root: &RepositoriesRoot,
    home_directory: &Path,
) -> Result<DesiredState, LoadFailure> {
    let mut read: Vec<(ParsedConfiguration, &PinnedSource)> = Vec::new();
    let mut failures: Vec<SourceFailure> = Vec::new();
    for source in sources {
        for attempt in source.load().await {
            match attempt {
                Ok(configuration) => read.push((configuration, source)),
                Err(failure) => failures.push(failure),
            }
        }
    }

    if let Some(refusal) = refusal_of(failures) {
        return Err(refusal);
    }

    if read.is_empty() {
        return Err(LoadFailure::NoConfigurationFound(
            sources.iter().map(PinnedSource::named).collect(),
        ));
    }

    let parsed_applicable: Vec<(ParsedConfiguration, &PinnedSource)> = read
        .into_iter()
        .filter(|(parsed, _)| parsed.reading.configuration.applies_to.selects(labels))
        .collect();

    if parsed_applicable.is_empty() {
        return Err(LoadFailure::NoneAppliesTo(labels));
    }

    let mut applicable: Vec<(LoadedConfiguration, &PinnedSource)> = Vec::new();
    let mut failures: Vec<SourceFailure> = Vec::new();
    for (parsed, source) in parsed_applicable {
        match parsed.settled(source).await {
            Ok(loaded) => applicable.push((loaded, source)),
            Err(failure) => failures.push(failure),
        }
    }

    if let Some(refusal) = refusal_of(failures) {
        return Err(refusal);
    }

    let estates = resolve_estates(
        repositories_root,
        applicable.iter().map(|(loaded, source)| ReadConfiguration {
            name: &loaded.name,
            configuration: &loaded.configuration,
            read_from: source.repository(),
            estate: loaded.estate.as_ref(),
        }),
    )
    .map_err(LoadFailure::Estates)?;

    let slots_per_bank = resolve_slots_per_bank(
        applicable
            .iter()
            .map(|(loaded, _)| (&loaded.name, &loaded.configuration)),
    )
    .map_err(LoadFailure::SlotsPerBank)?;

    let mut migrations: Vec<Migration> = Vec::new();
    let mut announcements: Vec<Notice> = Vec::new();
    let estate_names = estates.names().cloned().collect();
    let roots = EstateRoots::of(estates).map_err(LoadFailure::RepositoriesRoot)?;
    let mut resolved: Vec<ResolvedConfiguration> = Vec::new();
    for (loaded, source) in applicable {
        match loaded.pending {
            Pending::Nothing => {}
            Pending::Rewriting(migration) => migrations.push(migration),
            Pending::Announcing(notice) => announcements.push(notice),
        }
        resolved.push(
            ResolvedConfiguration::read(
                loaded.name,
                loaded.configuration,
                source.location(),
                &roots,
            )
            .map_err(LoadFailure::Unplaced)?,
        );
    }

    let machine_manifest = RenderedManifest::try_from(MachineManifest {
        labels,
        configuration_sources: sources
            .iter()
            .map(|source| source.named().recorded())
            .collect(),
        repositories_root: repositories_root.clone(),
        estates: estate_names,
        slots_per_bank,
    })
    .map_err(|failure| {
        LoadFailure::Irreconcilable(Irreconcilable::UnrenderableManifest(failure))
    })?;

    DesiredState::of(resolved, machine_manifest, home_directory)
        .map(|desired_state| desired_state.also_reporting(migrations, announcements))
        .map_err(LoadFailure::Irreconcilable)
}

#[derive(Debug)]
pub enum EnvironmentFailure {
    GitHubFetch {
        path: String,
        failure: octocrab::Error,
    },
    LocalRead {
        path: PathBuf,
        failure: io::Error,
    },
}

impl Display for EnvironmentFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            EnvironmentFailure::GitHubFetch { path, failure } => write!(
                formatter,
                "Could not read {path}: {}",
                github::told_with_causes(failure)
            ),
            EnvironmentFailure::LocalRead { path, failure } => write!(
                formatter,
                "Could not read {}: {}",
                path.display(),
                github::told_with_causes(failure)
            ),
        }
    }
}

impl std::error::Error for EnvironmentFailure {}

#[derive(Debug)]
pub struct EnvironmentFailures(Vec<EnvironmentFailure>);

impl EnvironmentFailures {
    fn of(failures: Vec<EnvironmentFailure>) -> Option<Self> {
        match failures.is_empty() {
            true => None,
            false => Some(Self(failures)),
        }
    }
}

impl Display for EnvironmentFailures {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let mut failures = self.0.iter();
        if let Some(first) = failures.next() {
            write!(formatter, "{first}")?;
        }
        failures.try_for_each(|failure| write!(formatter, "\n{failure}"))
    }
}

#[derive(Debug)]
enum SourceFailure {
    Environment(EnvironmentFailure),
    Unreadable(Unreadable),
}

impl From<EnvironmentFailure> for SourceFailure {
    fn from(failure: EnvironmentFailure) -> Self {
        Self::Environment(failure)
    }
}

impl From<Unreadable> for SourceFailure {
    fn from(unreadable: Unreadable) -> Self {
        Self::Unreadable(unreadable)
    }
}

fn refusal_of(failures: Vec<SourceFailure>) -> Option<LoadFailure> {
    let mut environment: Vec<EnvironmentFailure> = Vec::new();
    let mut unreadable: Vec<Unreadable> = Vec::new();
    for failure in failures {
        match failure {
            SourceFailure::Environment(failure) => environment.push(failure),
            SourceFailure::Unreadable(refusal) => unreadable.push(refusal),
        }
    }

    match (
        EnvironmentFailures::of(environment),
        Refusal::of(unreadable),
    ) {
        (None, None) => None,
        (None, Some(refusal)) => Some(LoadFailure::Unreadable(refusal)),
        (Some(failures), unreadable) => Some(LoadFailure::Environment {
            failures,
            unreadable,
        }),
    }
}

#[derive(Debug)]
pub enum LoadFailure {
    Unreadable(Refusal),
    Environment {
        failures: EnvironmentFailures,
        unreadable: Option<Refusal>,
    },
    NoConfigurationFound(Vec<ConfigurationSource>),
    NoneAppliesTo(Labels),
    Estates(EstateConflict),
    RepositoriesRoot(estates::DirectoryRefused),
    Unplaced(Unplaced),
    SlotsPerBank(SlotsPerBankUnsettled),
    Irreconcilable(Irreconcilable),
}

impl LoadFailure {
    pub fn is_answered_by_a_newer_build(&self) -> bool {
        self.unreadable().iter().any(Unreadable::is_too_new)
    }

    pub fn unreadable(&self) -> &[Unreadable] {
        match self {
            LoadFailure::Unreadable(refusal)
            | LoadFailure::Environment {
                unreadable: Some(refusal),
                ..
            } => refusal.unreadable(),
            LoadFailure::Environment {
                unreadable: None, ..
            }
            | LoadFailure::NoConfigurationFound(_)
            | LoadFailure::NoneAppliesTo(_)
            | LoadFailure::Unplaced(_)
            | LoadFailure::Estates(_)
            | LoadFailure::RepositoriesRoot(_)
            | LoadFailure::SlotsPerBank(_)
            | LoadFailure::Irreconcilable(_) => &[],
        }
    }
}

impl Display for LoadFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadFailure::Unreadable(refusal) => Display::fmt(refusal, formatter),
            LoadFailure::Environment {
                failures,
                unreadable,
            } => {
                write!(formatter, "{failures}")?;
                match unreadable {
                    Some(refusal) => write!(formatter, "\n{refusal}"),
                    None => Ok(()),
                }
            }
            LoadFailure::NoConfigurationFound(sources) => write!(
                formatter,
                "No configurations were found in any of the sources given: {}",
                sources
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            LoadFailure::NoneAppliesTo(labels) => write!(
                formatter,
                "No configuration in any of the sources given applies to a {} machine on a {} host",
                labels.class, labels.host
            ),
            LoadFailure::Estates(conflict) => Display::fmt(conflict, formatter),
            LoadFailure::RepositoriesRoot(refused) => {
                write!(formatter, "The repositories root is refused: {refused}")
            }
            LoadFailure::Unplaced(unplaced) => Display::fmt(unplaced, formatter),
            LoadFailure::SlotsPerBank(conflict) => Display::fmt(conflict, formatter),
            LoadFailure::Irreconcilable(reason) => Display::fmt(reason, formatter),
        }
    }
}

impl std::error::Error for LoadFailure {}

#[derive(Debug)]
pub struct Refusal(Vec<Unreadable>);

impl Refusal {
    pub fn of(unreadable: Vec<Unreadable>) -> Option<Self> {
        match unreadable.is_empty() {
            true => None,
            false => Some(Self(unreadable)),
        }
    }

    pub fn unreadable(&self) -> &[Unreadable] {
        &self.0
    }
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self.0.as_slice() {
            [only] => write!(formatter, "{only}"),
            several => {
                write!(
                    formatter,
                    "{} configurations could not be read:",
                    several.len()
                )?;
                several
                    .iter()
                    .try_for_each(|refusal| write!(formatter, "\n  {refusal}"))
            }
        }
    }
}

impl std::error::Error for Refusal {}

impl Display for ConfigurationSource {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigurationSource::LocalDirectory(directory) => {
                write!(formatter, "local:{}", directory.as_ref().display())
            }
            ConfigurationSource::GitHubRepository {
                repository,
                directory,
            } => write!(formatter, "github:{}", repository.path_named(directory)),
        }
    }
}

impl ConfigurationSource {
    pub fn recorded(&self) -> RecordedSource {
        RecordedSource::from(self.to_string())
    }
}

impl PinnedSource {
    async fn load(&self) -> Vec<Result<ParsedConfiguration, SourceFailure>> {
        match self.pin() {
            Pin::Checkout { directory, .. } => Self::load_local(directory.as_ref()),
            Pin::Commit {
                repository,
                directory,
                head,
            } => Self::load_from_github(repository, directory, head).await,
        }
    }

    fn load_local(directory: &Path) -> Vec<Result<ParsedConfiguration, SourceFailure>> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(failure) => {
                return vec![Err(SourceFailure::Environment(
                    EnvironmentFailure::LocalRead {
                        path: directory.to_path_buf(),
                        failure,
                    },
                ))];
            }
        };

        Self::read_from_entries(
            directory,
            entries.map(|entry| entry.map(|entry| entry.path())),
        )
    }

    fn read_from_entries(
        directory: &Path,
        entries: impl Iterator<Item = io::Result<PathBuf>>,
    ) -> Vec<Result<ParsedConfiguration, SourceFailure>> {
        let mut configuration_paths = Vec::new();
        let mut unread_entries = Vec::new();
        for entry in entries {
            match entry {
                Ok(path) => configuration_paths.push(path),
                Err(failure) => unread_entries.push(Err(SourceFailure::Environment(
                    EnvironmentFailure::LocalRead {
                        path: directory.to_path_buf(),
                        failure,
                    },
                ))),
            }
        }
        configuration_paths
            .retain(|path| path.is_file() && is_configuration_file(&path.to_string_lossy()));
        configuration_paths.sort();

        configuration_paths
            .into_iter()
            .map(|path| {
                let source = ConfigurationName::from(path.as_path());
                let contents =
                    fs::read_to_string(&path).map_err(|failure| EnvironmentFailure::LocalRead {
                        path: path.clone(),
                        failure,
                    })?;
                let reading = parse_configuration(&contents, &source)?;

                Ok(ParsedConfiguration {
                    name: source,
                    reading,
                    written: Written::Locally {
                        path,
                        read: contents,
                    },
                })
            })
            .chain(unread_entries)
            .collect()
    }

    async fn load_from_github(
        repository: &GitHubRepository,
        directory: &str,
        SourceHead { at, client }: &SourceHead,
    ) -> Vec<Result<ParsedConfiguration, SourceFailure>> {
        let entries = match github::list_directory(repository, directory, at, client).await {
            Ok(entries) => entries,
            Err(failure) => return vec![Err(SourceFailure::Environment(failure))],
        };

        let mut fetched: Vec<FetchedFile> = Vec::new();
        for path in configurations_among(entries) {
            let documents = github::get_file_contents(repository, &path, at, client).await;
            fetched.push(FetchedFile { path, documents });
        }
        parsed_from_github(repository, fetched)
    }
}

fn configurations_among(entries: Vec<Content>) -> Vec<String> {
    let mut paths: Vec<String> = entries
        .into_iter()
        .filter(|entry| entry.r#type == "file" && is_configuration_file(&entry.path))
        .map(|entry| entry.path)
        .collect();
    paths.sort();
    paths
}

#[derive(Debug)]
struct FetchedFile {
    path: String,
    documents: Result<Vec<Result<String>>, EnvironmentFailure>,
}

fn parsed_from_github(
    repository: &GitHubRepository,
    fetched: Vec<FetchedFile>,
) -> Vec<Result<ParsedConfiguration, SourceFailure>> {
    let mut parsed: Vec<Result<ParsedConfiguration, SourceFailure>> = Vec::new();
    for FetchedFile { path, documents } in fetched {
        let source = ConfigurationName::from(repository.path_named(&path));
        match documents {
            Err(failure) => parsed.push(Err(SourceFailure::Environment(failure))),
            Ok(documents) => parsed.extend(documents.into_iter().map(|decoded| {
                let contents = decoded.map_err(Unreadable::Malformed)?;
                let reading = parse_configuration(&contents, &source)?;
                Ok(ParsedConfiguration {
                    name: source.clone(),
                    reading,
                    written: Written::OnGitHub,
                })
            })),
        }
    }
    parsed
}

impl Pending {
    // ADR 0026
    fn of(
        name: &ConfigurationName,
        reading: &Reading,
        written: Written,
    ) -> Result<Self, SourceFailure> {
        let Some(from) = reading.migrated_from else {
            return Ok(Pending::Nothing);
        };
        Ok(match written {
            Written::Locally { path, read } => Pending::Rewriting(
                Migration::of(&path, read, &reading.configuration, from)
                    .map_err(Unreadable::Malformed)?,
            ),
            Written::OnGitHub => Pending::Announcing(Notice::SourceCannotBeRewritten {
                source: name.clone(),
                from,
            }),
        })
    }
}

impl ParsedConfiguration {
    async fn settled(self, source: &PinnedSource) -> Result<LoadedConfiguration, SourceFailure> {
        let Self {
            name,
            reading,
            written,
        } = self;
        let estate = match &reading.configuration.estate {
            None => None,
            Some(declaration) => Some(read_estate(declaration, source).await?),
        };

        let pending = Pending::of(&name, &reading, written)?;

        Ok(LoadedConfiguration {
            name,
            configuration: reading.configuration,
            estate,
            pending,
        })
    }
}

async fn read_estate(
    declaration: &EstateDeclaration,
    source: &PinnedSource,
) -> Result<ReadEstate, SourceFailure> {
    match source.pin() {
        Pin::Checkout { checkout, .. } => estate_in_checkout(declaration, checkout),
        Pin::Commit {
            repository, head, ..
        } => estate_on_github(declaration, repository, head).await,
    }
}

fn estate_in_checkout(
    declaration: &EstateDeclaration,
    checkout: &AbsoluteDirectory,
) -> Result<ReadEstate, SourceFailure> {
    let path = checkout
        .as_ref()
        .join(declaration.file_within_the_repository().as_path());
    let contents = fs::read_to_string(&path).map_err(|failure| EnvironmentFailure::LocalRead {
        path: path.clone(),
        failure,
    })?;

    decoded_estate(declaration, EstateFileName::from(path.as_path()), &contents)
}

async fn estate_on_github(
    declaration: &EstateDeclaration,
    repository: &GitHubRepository,
    SourceHead { at, client }: &SourceHead,
) -> Result<ReadEstate, SourceFailure> {
    let file_path = declaration.file_within_the_repository().to_string();
    let file = EstateFileName::from(repository.path_named(&file_path));
    let documents = github::get_file_contents(repository, &file_path, at, client).await?;

    estate_answered_with(declaration, file, documents)
}

fn estate_answered_with(
    declaration: &EstateDeclaration,
    file: EstateFileName,
    documents: Vec<Result<String>>,
) -> Result<ReadEstate, SourceFailure> {
    let [document] = <[_; 1]>::try_from(documents).map_err(|documents| {
        Unreadable::Malformed(anyhow!(
            "{file} names {} entries on GitHub rather than one file",
            documents.len()
        ))
    })?;
    let contents = document.map_err(Unreadable::Malformed)?;

    decoded_estate(declaration, file, &contents)
}

fn decoded_estate(
    declaration: &EstateDeclaration,
    file: EstateFileName,
    contents: &str,
) -> Result<ReadEstate, SourceFailure> {
    ReadEstate::decoded(declaration.name.clone(), file, contents)
        .map_err(|refused| Unreadable::Malformed(anyhow::Error::new(refused)).into())
}

#[cfg(test)]
mod tests;
