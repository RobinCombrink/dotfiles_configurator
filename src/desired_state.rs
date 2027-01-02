use {
    crate::{
        configuration_source::AbsoluteDirectory, currency,
        machine::workspace_reading::WorkspaceReading,
    },
    configuration::{
        Application, ApplicationSource, BuildProfile, CargoWorkspace, Configuration,
        ConfigurationName, DeclaredNotice, EnvironmentVariable, GitHubRepository, Host, Identity,
        LinkSource, Migration, Notice, PackageName, Registration, RenderedManifest, Requirement,
        Resource, ResourceKind, SearchPathDirectory, SearchPathEntry, Selector, Symlink, Tool,
        WorkspaceRepository,
    },
    estates::{Directory, DirectoryRefused, Estates, Read, ReadAnswer, Subject},
    github_owner::Owner,
    machine_manifest_document::EstateName,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::{Display, Formatter},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

#[cfg(target_family = "windows")]
use configuration::Package;

// ADR 0025
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceLocation {
    Repository(GitHubRepository),
    Checkout(AbsoluteDirectory),
}

// ADR 0051
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceTree {
    Clone {
        repository: GitHubRepository,
        directory: PathBuf,
    },
    Checkout(AbsoluteDirectory),
}

impl SourceTree {
    pub fn directory(&self) -> &Path {
        match self {
            SourceTree::Clone { directory, .. } => directory,
            SourceTree::Checkout(directory) => directory.as_ref(),
        }
    }

    pub fn repository(&self) -> Option<&GitHubRepository> {
        match self {
            SourceTree::Clone { repository, .. } => Some(repository),
            SourceTree::Checkout(_) => None,
        }
    }

    pub fn named_with_its_directory(&self) -> String {
        match self {
            SourceTree::Clone {
                repository,
                directory,
            } => format!("{} at {}", workspace_in(repository), directory.display()),
            checkout @ SourceTree::Checkout(_) => checkout.to_string(),
        }
    }

    fn as_a_workspace(&self) -> String {
        match self {
            SourceTree::Clone { repository, .. } => workspace_in(repository),
            checkout @ SourceTree::Checkout(_) => checkout.to_string(),
        }
    }

    fn requirement(&self) -> Option<Requirement> {
        self.repository()
            .map(|repository| Requirement::ClonedRepository {
                repository: repository.clone(),
                clone_directory: self.directory().to_path_buf(),
            })
    }
}

impl Display for SourceTree {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            SourceTree::Clone { repository, .. } => Display::fmt(repository, formatter),
            SourceTree::Checkout(directory) => write!(
                formatter,
                "the cargo workspace at {}",
                directory.as_ref().display()
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstateRoots {
    estates: Estates,
    repositories_root: Directory,
}

impl EstateRoots {
    pub fn of(estates: Estates) -> Result<Arc<Self>, DirectoryRefused> {
        let repositories_root =
            Directory::try_from(estates.repositories_root().as_path().to_path_buf())?;
        Ok(Arc::new(Self {
            estates,
            repositories_root,
        }))
    }

    fn estate_holding(&self, owner: &Owner) -> Option<&EstateName> {
        self.estates.estate_of(owner)
    }

    fn clone_directory_in(&self, estate: &EstateName, repository: &GitHubRepository) -> PathBuf {
        self.repositories_root
            .estate_root(estate)
            .as_path()
            .join(repository.repository.as_ref())
    }
}

// ADR 0027
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigurationOrigin {
    files_root: SourceTree,
    roots: Arc<EstateRoots>,
    declared_estate: Option<EstateName>,
}

impl ConfigurationOrigin {
    fn estate_placing(&self, owner: &Owner) -> Option<&EstateName> {
        self.roots
            .estate_holding(owner)
            .or(self.declared_estate.as_ref())
    }

    fn clone_directory(&self, repository: &GitHubRepository) -> Option<PathBuf> {
        self.estate_placing(&repository.owner)
            .map(|estate| self.roots.clone_directory_in(estate, repository))
    }

    fn directory_asked_from(&self, owner: &Owner) -> Directory {
        let repositories_root = &self.roots.repositories_root;
        match self.estate_placing(owner) {
            Some(estate) => repositories_root.estate_root(estate),
            None => repositories_root.clone(),
        }
    }

    // ADR 0052
    fn reading_as(&self, owner: &Owner) -> ReadAnswer {
        self.roots.estates.credential_for::<Read>(
            Subject::Owner(owner.clone()),
            &self.directory_asked_from(owner),
        )
    }
}

// ADR 0051
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcedWorkspace {
    pub source: SourceTree,
    pub profile: Option<BuildProfile>,
}

impl SourcedWorkspace {
    fn built_with(&self) -> BuildProfile {
        self.profile.clone().unwrap_or_default()
    }

    fn resolves_alike(&self, other: &Self) -> bool {
        self.source == other.source && self.built_with() == other.built_with()
    }
}

impl Display for SourcedWorkspace {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.source.as_a_workspace())
    }
}

fn workspace_in(repository: &GitHubRepository) -> String {
    format!("the cargo workspace in {repository}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Configuration(ConfigurationOrigin),
    Run,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved<T, O = Origin> {
    value: T,
    origin: O,
}

pub type ResolvedResource = Resolved<Resource>;
pub type ResolvedWorkspace = Resolved<SourcedWorkspace, ConfigurationOrigin>;
pub type ResolvedNotice = Resolved<DeclaredNotice, ConfigurationOrigin>;

impl<T, O> Resolved<T, O> {
    pub fn declared(&self) -> &T {
        &self.value
    }
}

impl<T> Resolved<T> {
    pub fn of_the_run(value: T) -> Self {
        Self {
            value,
            origin: Origin::Run,
        }
    }

    pub fn is_the_runs(&self) -> bool {
        self.origin == Origin::Run
    }

    fn configuration_origin(&self) -> Option<&ConfigurationOrigin> {
        match &self.origin {
            Origin::Configuration(origin) => Some(origin),
            Origin::Run => None,
        }
    }

    pub fn files_root(&self) -> Option<&Path> {
        self.configuration_origin()
            .map(|origin| origin.files_root.directory())
    }

    pub fn clone_directory(&self, repository: &GitHubRepository) -> Option<PathBuf> {
        self.configuration_origin()
            .and_then(|origin| origin.clone_directory(repository))
    }
}

impl ResolvedWorkspace {
    pub fn resolves_alike(&self, other: &Self) -> bool {
        self.value.resolves_alike(&other.value)
    }

    pub fn source(&self) -> &SourceTree {
        &self.value.source
    }

    pub fn profile(&self) -> Option<&BuildProfile> {
        self.value.profile.as_ref()
    }

    pub fn clone_directory(&self) -> PathBuf {
        self.source().directory().to_path_buf()
    }

    // ADR 0056
    pub fn fetched_from(&self) -> Option<(&GitHubRepository, ReadAnswer)> {
        self.source()
            .repository()
            .map(|repository| (repository, self.origin.reading_as(&repository.owner)))
    }

    pub fn members(&self, reading: &WorkspaceReading) -> Vec<WorkspaceMember> {
        reading
            .members
            .keys()
            .map(|crate_name| WorkspaceMember {
                crate_name: crate_name.clone(),
                workspace: self.clone(),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMember {
    crate_name: PackageName,
    workspace: ResolvedWorkspace,
}

impl WorkspaceMember {
    fn resolves_alike(&self, other: &Self) -> bool {
        self.crate_name == other.crate_name && self.workspace.resolves_alike(&other.workspace)
    }

    pub fn crate_name(&self) -> &PackageName {
        &self.crate_name
    }

    pub fn workspace(&self) -> &ResolvedWorkspace {
        &self.workspace
    }

    pub fn clone_directory(&self) -> PathBuf {
        self.workspace.clone_directory()
    }

    pub fn identity(&self) -> Identity {
        Identity::CargoCrate(self.crate_name.clone())
    }

    fn requirements(&self) -> Vec<Requirement> {
        let mut requirements = vec![
            Requirement::Tool(Tool::Cargo),
            Requirement::Tool(Tool::Git),
            Requirement::CargoBinariesOnSearchPath,
        ];
        requirements.sort();
        requirements
    }
}

impl Display for WorkspaceMember {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "package cargo {}", self.crate_name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Precedence {
    TheRunningBuild,
    Declared(ResourceKind),
}

impl ResolvedResource {
    pub fn kind(&self) -> ResourceKind {
        self.value.kind()
    }

    pub fn identity(&self, home_directory: &Path) -> Option<Identity> {
        self.value.identity_within(
            |repository| self.clone_directory(repository),
            home_directory,
        )
    }

    // ADR 0063
    pub fn linking(&self, symlink: Symlink) -> Self {
        Self {
            value: Resource::Symlink(symlink),
            origin: self.origin.clone(),
        }
    }

    // ADR 0019
    pub fn replaces_the_running_build(&self) -> bool {
        match &self.value {
            Resource::Application(Application::ReleasedBinary(binary)) => {
                *binary == currency::own_currency()
            }
            Resource::Application(Application::Installer(_))
            | Resource::Repository(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_)
            | Resource::Command(_) => false,
        }
    }

    // ADR 0004, ADR 0035
    pub fn precedence(&self) -> Precedence {
        match self.replaces_the_running_build() {
            true => Precedence::TheRunningBuild,
            false => Precedence::Declared(self.kind()),
        }
    }

    pub fn reads_github_as(&self) -> Option<ReadAnswer> {
        match &self.value {
            Resource::Repository(clone) => Some(self.reading_as(&clone.repository.owner)),
            _ => self.release_read().map(|(_, answer)| answer),
        }
    }

    pub fn release_read(&self) -> Option<(GitHubRepository, ReadAnswer)> {
        let repository = match &self.value {
            Resource::Application(Application::ReleasedBinary(binary)) => binary.repository.clone(),
            Resource::Application(Application::Installer(installer)) => match &installer.source {
                ApplicationSource::GitHubRelease {
                    owner, repository, ..
                } => GitHubRepository {
                    owner: owner.clone(),
                    repository: repository.clone(),
                },
                ApplicationSource::Uri { .. } => return None,
            },
            Resource::Repository(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_)
            | Resource::Command(_) => return None,
        };
        // ADR 0019
        let answer = match repository == currency::own_release_repository() {
            true => ReadAnswer::Anonymous,
            false => self.reading_as(&repository.owner),
        };
        Some((repository, answer))
    }

    fn reading_as(&self, owner: &Owner) -> ReadAnswer {
        match self.configuration_origin() {
            Some(origin) => origin.reading_as(owner),
            None => ReadAnswer::Anonymous,
        }
    }

    pub fn resolves_alike(&self, other: &Self, home_directory: &Path) -> bool {
        self.value == other.value
            && self.is_the_runs() == other.is_the_runs()
            && self.files_root() == other.files_root()
            && self.identity(home_directory) == other.identity(home_directory)
            && self.placement() == other.placement()
            && self.requirements() == other.requirements()
    }

    fn placement(&self) -> Option<PathBuf> {
        self.value
            .repository_named()
            .and_then(|repository| self.clone_directory(repository))
    }

    pub fn requirements(&self) -> Vec<Requirement> {
        let mut requirements = self.value.tool_requirements();
        requirements.extend(self.files_requirement());
        requirements.sort();
        requirements.dedup();
        requirements
    }

    fn files_requirement(&self) -> Option<Requirement> {
        match &self.value {
            Resource::Symlink(symlink) => match &symlink.source {
                LinkSource::DotfilesRepository(_) => self
                    .configuration_origin()
                    .and_then(|origin| origin.files_root.requirement()),
                LinkSource::DeclaredRepository(within) => self
                    .clone_directory(&within.repository)
                    .map(|clone_directory| Requirement::ClonedRepository {
                        repository: within.repository.clone(),
                        clone_directory,
                    }),
            },
            Resource::DirectoryLinks(_) => self
                .configuration_origin()
                .and_then(|origin| origin.files_root.requirement()),
            Resource::Repository(_)
            | Resource::Application(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::Registration(_)
            | Resource::Command(_) => None,
        }
    }
}

impl<T: std::fmt::Display, O> std::fmt::Display for Resolved<T, O> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.value, formatter)
    }
}

#[cfg(target_family = "windows")]
const CARGO_BINARIES_FIRST: &str = "cargo binaries first on the Machine PATH";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeSetResource {
    Declared(ResolvedResource),
    Member(WorkspaceMember),
    #[cfg(target_family = "windows")]
    CargoBinariesFirst,
}

impl ChangeSetResource {
    pub fn kind(&self) -> ResourceKind {
        match self {
            ChangeSetResource::Declared(resource) => resource.kind(),
            ChangeSetResource::Member(_) => ResourceKind::Package,
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => ResourceKind::EnvironmentVariable,
        }
    }

    pub fn name(&self) -> String {
        match self {
            ChangeSetResource::Declared(resource) => resource.declared().name(),
            ChangeSetResource::Member(member) => member.crate_name.to_string(),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => CARGO_BINARIES_FIRST.to_owned(),
        }
    }

    pub fn identity(&self, home_directory: &Path) -> Option<Identity> {
        match self {
            ChangeSetResource::Declared(resource) => resource.identity(home_directory),
            ChangeSetResource::Member(member) => Some(member.identity()),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => Some(Identity::CargoBinariesFirst),
        }
    }

    pub fn resolves_alike(&self, other: &Self, home_directory: &Path) -> bool {
        match (self, other) {
            (ChangeSetResource::Declared(one), ChangeSetResource::Declared(another)) => {
                one.resolves_alike(another, home_directory)
            }
            (ChangeSetResource::Member(one), ChangeSetResource::Member(another)) => {
                one.resolves_alike(another)
            }
            #[cfg(target_family = "windows")]
            (ChangeSetResource::CargoBinariesFirst, ChangeSetResource::CargoBinariesFirst) => true,
            _ => false,
        }
    }

    // ADR 0051
    pub fn claim(&self) -> ResourceClaim {
        match self {
            ChangeSetResource::Member(member) => ResourceClaim::Member {
                member: member.crate_name.clone(),
                workspace: member.workspace.source().clone(),
                profile: member.workspace.value.built_with(),
            },
            ChangeSetResource::Declared(resource) => ResourceClaim::Declared(resource.clone()),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => ResourceClaim::CargoBinariesFirst,
        }
    }

    pub fn requirements(&self) -> Vec<Requirement> {
        match self {
            ChangeSetResource::Declared(resource) => resource.requirements(),
            ChangeSetResource::Member(member) => member.requirements(),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => Vec::new(),
        }
    }

    pub fn reads_github_as(&self) -> Option<ReadAnswer> {
        match self {
            ChangeSetResource::Declared(resource) => resource.reads_github_as(),
            // ADR 0057
            ChangeSetResource::Member(_) => None,
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => None,
        }
    }

    pub fn precedence(&self) -> Precedence {
        match self {
            ChangeSetResource::Declared(resource) => resource.precedence(),
            ChangeSetResource::Member(_) => Precedence::Declared(ResourceKind::Package),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => {
                Precedence::Declared(ResourceKind::EnvironmentVariable)
            }
        }
    }

    pub fn replaces_the_running_build(&self) -> bool {
        match self {
            ChangeSetResource::Declared(resource) => resource.replaces_the_running_build(),
            ChangeSetResource::Member(_) => false,
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => false,
        }
    }

    pub fn can_be_read_back(&self) -> bool {
        match self {
            ChangeSetResource::Declared(resource) => resource.declared().can_be_read_back(),
            ChangeSetResource::Member(_) => true,
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => true,
        }
    }

    #[cfg(target_family = "windows")]
    pub fn installs_into_the_cargo_binaries_directory(&self) -> bool {
        let resource = match self {
            ChangeSetResource::Declared(resource) => resource,
            ChangeSetResource::Member(_) => return true,
            ChangeSetResource::CargoBinariesFirst => return false,
        };
        match resource.declared() {
            Resource::Package(Package::Cargo(_)) => true,
            Resource::Repository(_)
            | Resource::Application(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_)
            | Resource::Command(_) => false,
        }
    }
}

impl Display for ChangeSetResource {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ChangeSetResource::Declared(resource) => Display::fmt(resource, formatter),
            ChangeSetResource::Member(member) => Display::fmt(member, formatter),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => formatter.write_str(CARGO_BINARIES_FIRST),
        }
    }
}

// ADR 0051
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceClaim {
    Member {
        member: PackageName,
        workspace: SourceTree,
        profile: BuildProfile,
    },
    Declared(ResolvedResource),
    #[cfg(target_family = "windows")]
    CargoBinariesFirst,
}

impl Display for ResourceClaim {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ResourceClaim::Member {
                member,
                workspace,
                profile,
            } => write!(
                formatter,
                "package cargo {member} of {}, built with the profile {profile}",
                workspace.as_a_workspace()
            ),
            ResourceClaim::Declared(resource) => Display::fmt(resource, formatter),
            #[cfg(target_family = "windows")]
            ResourceClaim::CargoBinariesFirst => formatter.write_str(CARGO_BINARIES_FIRST),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "Resolving the declared workspaces and directory links made conflicting claims on {identity}. \
     No machine could satisfy both:\n  {first}\n  {second}"
)]
pub struct ConflictingClaims {
    pub identity: Identity,
    pub first: Box<ResourceClaim>,
    pub second: Box<ResourceClaim>,
}

pub struct ResolvedConfiguration {
    name: ConfigurationName,
    origin: ConfigurationOrigin,
    selector: Selector,
    workspaces: Vec<SourcedWorkspace>,
    resources: Vec<Resource>,
    notices: Vec<DeclaredNotice>,
}

impl ResolvedConfiguration {
    pub fn read(
        name: ConfigurationName,
        configuration: Configuration,
        location: SourceLocation,
        roots: &Arc<EstateRoots>,
    ) -> Result<Self, Unplaced> {
        let files_root = match location {
            SourceLocation::Repository(repository) => {
                let Some(estate) = roots.estate_holding(&repository.owner) else {
                    return Err(Unplaced::Source {
                        configuration: name,
                        repository,
                    });
                };
                SourceTree::Clone {
                    directory: roots.clone_directory_in(estate, &repository),
                    repository,
                }
            }
            SourceLocation::Checkout(directory) => SourceTree::Checkout(directory),
        };
        let origin = ConfigurationOrigin {
            files_root,
            roots: Arc::clone(roots),
            declared_estate: configuration
                .estate
                .as_ref()
                .map(|estate| estate.name.clone()),
        };

        let resources: Vec<Resource> = configuration
            .resources
            .into_iter()
            .chain(
                configuration
                    .estate
                    .as_ref()
                    .map(|estate| Resource::Symlink(estate.link())),
            )
            .collect();
        if let Some((resource, repository)) = resources.iter().find_map(|resource| {
            resource
                .repository_named()
                .filter(|repository| origin.clone_directory(repository).is_none())
                .map(|repository| (resource, repository))
        }) {
            return Err(Unplaced::Declared {
                configuration: name,
                declared: resource.to_string(),
                repository: repository.clone(),
            });
        }

        let mut workspaces = Vec::new();
        for CargoWorkspace {
            repository,
            profile,
        } in configuration.workspaces
        {
            let source = match repository {
                WorkspaceRepository::ConfigurationSource => origin.files_root.clone(),
                WorkspaceRepository::GitHub(repository) => {
                    let Some(directory) = origin.clone_directory(&repository) else {
                        return Err(Unplaced::Declared {
                            configuration: name,
                            declared: workspace_in(&repository),
                            repository,
                        });
                    };
                    SourceTree::Clone {
                        repository,
                        directory,
                    }
                }
            };
            workspaces.push(SourcedWorkspace { source, profile });
        }

        Ok(Self {
            name,
            origin,
            selector: configuration.applies_to,
            workspaces,
            resources,
            notices: configuration.notices,
        })
    }

    pub fn name(&self) -> &ConfigurationName {
        &self.name
    }

    pub fn selector(&self) -> Selector {
        self.selector
    }

    fn pair<T>(&self, value: T) -> Resolved<T, ConfigurationOrigin> {
        Resolved {
            value,
            origin: self.origin.clone(),
        }
    }

    fn declaring<T>(&self, value: T) -> Resolved<T> {
        Resolved {
            value,
            origin: Origin::Configuration(self.origin.clone()),
        }
    }

    fn resources(&self) -> Vec<ResolvedResource> {
        let files_come_from = self
            .origin
            .files_root
            .repository()
            .cloned()
            .map(|repository| self.declaring(Resource::Repository(repository.into())));

        files_come_from
            .into_iter()
            .chain(
                self.resources
                    .iter()
                    .cloned()
                    .map(|resource| self.declaring(resource)),
            )
            .collect()
    }

    fn workspaces(&self) -> Vec<ResolvedWorkspace> {
        self.workspaces
            .iter()
            .cloned()
            .map(|workspace| self.pair(workspace))
            .collect()
    }

    fn notices(&self) -> Vec<ResolvedNotice> {
        self.notices
            .iter()
            .cloned()
            .map(|notice| self.pair(notice))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesiredState {
    pub host: Host,
    pub files_roots: BTreeSet<PathBuf>,
    pub resources: Vec<ResolvedResource>,
    pub workspaces: Vec<ResolvedWorkspace>,
    pub notices: Vec<ResolvedNotice>,
    pub migrations: Vec<Migration>,
    pub announcements: Vec<Notice>,
    pub undeclared: Vec<Identity>,
}

impl DesiredState {
    pub fn also_reporting(
        mut self,
        migrations: Vec<Migration>,
        announcements: Vec<Notice>,
    ) -> Self {
        self.migrations = migrations;
        self.announcements = announcements;
        self
    }

    pub fn of(
        configurations: Vec<ResolvedConfiguration>,
        machine_manifest: RenderedManifest,
        home_directory: &Path,
    ) -> Result<Self, Irreconcilable> {
        let mut workspaces: Vec<ResolvedWorkspace> = Vec::new();
        let mut notices: Vec<ResolvedNotice> = Vec::new();
        let mut claimed: BTreeMap<Identity, Claim> = BTreeMap::new();

        // ADR 0019
        let own_currency = Resolved::of_the_run(Resource::Application(
            Application::ReleasedBinary(currency::own_currency()),
        ));
        // ADR 0017
        let own_binaries_are_reachable = Resolved::of_the_run(Resource::EnvironmentVariable(
            EnvironmentVariable::SearchPathEntry(SearchPathEntry {
                directory: SearchPathDirectory::ToolBinaries,
            }),
        ));

        let prerequisites_are_reachable = Resolved::of_the_run(Resource::EnvironmentVariable(
            EnvironmentVariable::SearchPathEntry(SearchPathEntry {
                directory: SearchPathDirectory::Prerequisites,
            }),
        ));

        let host = machine_manifest.host();
        // ADR 0030
        let machine_manifest = Resolved::of_the_run(Resource::Registration(
            Registration::MachineManifest(machine_manifest),
        ));

        let mut resources: Vec<ResolvedResource> = Vec::new();
        let mut undeclared: Vec<Identity> = Vec::new();
        for carried in [
            own_currency,
            own_binaries_are_reachable,
            prerequisites_are_reachable,
            machine_manifest,
        ] {
            if let Some(identity) = carried.identity(home_directory) {
                claimed.insert(
                    identity.clone(),
                    Claim {
                        by: ConfigurationName::from(THIS_BUILD),
                        resource: carried.clone(),
                    },
                );
                undeclared.push(identity);
            }
            resources.push(carried);
        }

        for configuration in &configurations {
            let source = configuration.name();
            for resource in configuration.resources() {
                let Some(identity) = resource.identity(home_directory) else {
                    resources.push(resource);
                    continue;
                };
                if let Some(claim) = claimed.get(&identity) {
                    if claim.resource.resolves_alike(&resource, home_directory) {
                        continue;
                    }
                    return Err(Irreconcilable::ConflictingClaims {
                        identity,
                        first: Box::new(claim.clone()),
                        second: Box::new(Claim {
                            by: source.clone(),
                            resource,
                        }),
                    });
                }
                claimed.insert(
                    identity,
                    Claim {
                        by: source.clone(),
                        resource: resource.clone(),
                    },
                );
                resources.push(resource);
            }

            for workspace in configuration.workspaces() {
                if !workspaces
                    .iter()
                    .any(|kept: &ResolvedWorkspace| kept.resolves_alike(&workspace))
                {
                    workspaces.push(workspace);
                }
            }

            notices.extend(configuration.notices());
        }

        let files_roots = configurations
            .iter()
            .map(|configuration| configuration.origin.files_root.directory().to_path_buf())
            .collect();

        Ok(Self {
            host,
            files_roots,
            resources,
            workspaces,
            notices,
            migrations: Vec::new(),
            announcements: Vec::new(),
            undeclared,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    by: ConfigurationName,
    resource: ResolvedResource,
}

// ADR 0025
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unplaced {
    #[error(
        "{configuration} is read from {repository}, whose owner {owner} is in no estate, so there \
         is no estate root to clone it into. Key {owner} in an estate's owners.",
        owner = .repository.owner
    )]
    Source {
        configuration: ConfigurationName,
        repository: GitHubRepository,
    },
    #[error(
        "{configuration} declares {declared}, whose owner {owner} is in no estate, and declares \
         no estate of its own to clone {repository} into. Key {owner} in an estate's owners, or \
         declare an estate in {configuration}.",
        owner = .repository.owner
    )]
    Declared {
        configuration: ConfigurationName,
        declared: String,
        repository: GitHubRepository,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Irreconcilable {
    #[error(
        "{} and {} make conflicting claims on {identity}. No machine could satisfy both:\n  {}\n  {}",
        .second.by, .first.by, .first.resource, .second.resource
    )]
    ConflictingClaims {
        identity: Identity,
        first: Box<Claim>,
        second: Box<Claim>,
    },
    #[error("The machine manifest could not be written out: {0}")]
    UnrenderableManifest(serde_json::Error),
}

const THIS_BUILD: &str = "this build";

#[cfg(test)]
mod tests;
