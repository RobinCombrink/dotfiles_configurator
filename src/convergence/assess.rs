#[cfg(target_family = "windows")]
use crate::machine::environment_reading::SearchPathPlace;
use {
    crate::{
        convergence::{
            Assessment, DriftReason, Finding, Impediment, ReadSource, SourceReading,
            UnreadableReason,
            cargo_listing::{InstalledFrom, installed_crates},
            marked_folders::MarkedFolders,
            member_currency::{OwnCopies, OwnCopy, judged, own_copies_of, resolution_of},
            search_path_directory, symlink_location,
        },
        currency::{own_release, own_release_repository},
        desired_state::{ChangeSetResource, DesiredState, ResolvedResource, WorkspaceMember},
        machine::{
            CommandOutput, Exited, FailedExit, ReadInvocation, ReadMachine, VersionReportFailure,
            build_cache::CloneName,
            claude_mcp::says_no_such_server,
            dart_reading::{DartMirrors, DartReading},
            environment_reading::SearchPathReading,
            fvm_reading::{self, FlutterInUse, FvmInstallation, FvmReadFailure, WantedFlutter},
            release_reading::ReleaseReading,
            workspace_reading::WorkspaceReading,
        },
        prerequisite::{SignIn, SignInStanding, SignInStandings},
    },
    configuration::{
        Application, BinaryName, CargoPackage, CargoSource, ClaudeMcpServer, Command, CrateVersion,
        DartPackage, DotnetToolId, DotnetToolPackage, DotnetToolVersion, EnvironmentVariable,
        FlutterSdkPackage, FlutterVersion, GitHubRepository, Installer, MachineManifest, Package,
        PackageCurrency, PackageName, Registration, ReleasedBinary, RenderedManifest,
        RepositoryClone, Requirement, Resource, SearchPathEntry, Symlink, Tool, UvToolName,
        UvToolPackage, UvToolVersion, Variable, Version, WingetPackage, WingetPackageId,
        WingetVersion,
    },
    estates::{Account, ReadAnswer},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

// ADR 0010
#[derive(Debug, Clone)]
pub struct SourceReadings {
    winget_packages: SourceReading<String>,
    winget_upgrades: SourceReading<WingetUpgradeListing>,
    cargo_crates: SourceReading<String>,
    uv_tools: SourceReading<String>,
    uv_outdated_tools: SourceReading<String>,
    dotnet_tools: SourceReading<String>,
    newest_dotnet_tools: BTreeMap<DotnetToolId, SourceReading<DotnetToolVersion>>,
    flutter_installations: SourceReading<Vec<FvmInstallation>>,
    flutter_default_link: SourceReading<PathBuf>,
    newest_flutter: SourceReading<FlutterVersion>,
    workspaces: BTreeMap<PathBuf, SourceReading<Option<WorkspaceReading>>>,
    own_copies: BTreeMap<PathBuf, OwnCopies>,
    marked_folders: BTreeMap<MarkedFolders, SourceReading<BTreeSet<PathBuf>>>,
    releases: BTreeMap<GitHubRepository, SourceReading<Option<ReleaseReading>>>,
    newest_crates: BTreeMap<PackageName, SourceReading<CrateVersion>>,
    dart_mirrors: SourceReading<DartMirrors>,
    search_path: SourceReading<SearchPathReading>,
    sign_ins: SignInStandings,
}

impl SourceReadings {
    pub async fn read_for(
        desired_state: &DesiredState,
        machine: &impl ReadMachine,
        sign_ins: &SignInStandings,
    ) -> Self {
        let mut winget_is_needed = false;
        let mut winget_upgrades_are_needed = false;
        let mut uv_is_needed = false;
        let mut dotnet_is_needed = false;
        let mut searched_dotnet_tools: BTreeSet<DotnetToolId> = BTreeSet::new();
        let mut fvm_is_needed = false;
        let mut newest_flutter_is_needed = false;
        let mut cargo_is_needed = !desired_state.workspaces.is_empty();
        let mut search_path_is_needed = false;
        let mut dart_is_needed = false;
        let mut released_from: BTreeMap<GitHubRepository, ReadAnswer> = BTreeMap::new();
        let mut kept_at_newest: BTreeSet<PackageName> = BTreeSet::new();
        for resource in &desired_state.resources {
            if let Some((repository, answer)) = resource.release_read() {
                read_as(&mut released_from, repository, answer);
            }
            match resource.declared() {
                Resource::Package(Package::Winget(package)) => {
                    winget_is_needed = true;
                    winget_upgrades_are_needed |= package.version.is_latest();
                }
                Resource::Package(Package::Cargo(package)) => {
                    cargo_is_needed = true;
                    if let CargoSource::Registry {
                        version: PackageCurrency::Latest,
                    } = package.source
                    {
                        kept_at_newest.insert(package.crate_name.clone());
                    }
                }
                Resource::Package(Package::UvTool(_)) => uv_is_needed = true,
                Resource::Package(Package::DotnetTool(package)) => {
                    dotnet_is_needed = true;
                    if package.version.is_latest() {
                        searched_dotnet_tools.insert(package.id.clone());
                    }
                }
                Resource::Package(Package::Fvm(package)) => {
                    fvm_is_needed = true;
                    newest_flutter_is_needed |= package.version.is_latest();
                }
                Resource::Package(Package::Dart(_)) => {
                    dart_is_needed = true;
                    search_path_is_needed = true;
                }
                Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(_)) => {
                    search_path_is_needed = true;
                }
                Resource::Application(_)
                | Resource::Repository(_)
                | Resource::EnvironmentVariable(EnvironmentVariable::Variable(_))
                | Resource::Symlink(_)
                | Resource::DirectoryLinks(_)
                | Resource::Registration(_)
                | Resource::Command(_) => {}
            }
        }

        let mut releases = BTreeMap::new();
        for (repository, answer) in released_from {
            let latest = match &answer {
                _ if repository == own_release_repository() => own_release(machine).await,
                ReadAnswer::As(reached) => machine.latest_release(&repository, reached).await,
                ReadAnswer::Anonymous => machine.latest_release_anonymously(&repository).await,
            };
            let reading = match latest {
                Ok(release) => SourceReading::Read(release),
                Err(failure) => SourceReading::Unreadable(UnreadableReason::read_failed(failure)),
            };
            releases.insert(repository, reading);
        }

        let mut newest_crates = BTreeMap::new();
        for crate_name in kept_at_newest {
            let reading = match machine.newest_published_crate(&crate_name).await {
                Ok(newest) => SourceReading::Read(newest),
                Err(failure) => SourceReading::Unreadable(UnreadableReason::read_failed(failure)),
            };
            newest_crates.insert(crate_name, reading);
        }

        let newest_dotnet_tools = searched_dotnet_tools
            .into_iter()
            .map(|id| {
                let reading = read_newest_dotnet_tool(&id, machine);
                (id, reading)
            })
            .collect();

        let mut workspaces = BTreeMap::new();
        let mut own_copies = BTreeMap::new();
        for workspace in &desired_state.workspaces {
            let repository_path = workspace.clone_directory();
            let reading = match machine.read_cargo_workspace(&repository_path) {
                Ok(tracked) => {
                    SourceReading::Read(tracked.map(|tracked| tracked.on(desired_state.host)))
                }
                Err(failure) => SourceReading::Unreadable(UnreadableReason::read_failed(failure)),
            };
            if let SourceReading::Read(Some(reading)) = &reading {
                own_copies.insert(
                    repository_path.clone(),
                    own_copies_of(reading, &repository_path, machine),
                );
            }
            workspaces.insert(repository_path, reading);
        }
        search_path_is_needed |= !desired_state.workspaces.is_empty();

        let marked_folders = desired_state
            .resources
            .iter()
            .filter_map(MarkedFolders::linked_by)
            .map(|folders| {
                let reading = match folders.names(machine) {
                    Ok(names) => SourceReading::Read(names),
                    Err(failure) => {
                        SourceReading::Unreadable(UnreadableReason::read_failed(failure))
                    }
                };
                (folders, reading)
            })
            .collect();

        Self {
            winget_packages: read_listing(
                winget_is_needed,
                ReadInvocation::WingetInstalledPackages,
                machine,
            ),
            winget_upgrades: read_winget_upgrades(winget_upgrades_are_needed, machine),
            cargo_crates: read_listing(
                cargo_is_needed,
                ReadInvocation::CargoInstalledCrates,
                machine,
            ),
            uv_tools: read_listing(uv_is_needed, ReadInvocation::UvInstalledTools, machine),
            uv_outdated_tools: read_listing(uv_is_needed, ReadInvocation::UvOutdatedTools, machine),
            dotnet_tools: read_listing(
                dotnet_is_needed,
                ReadInvocation::DotnetInstalledTools,
                machine,
            ),
            newest_dotnet_tools,
            flutter_installations: read_fvm(
                fvm_is_needed,
                ReadInvocation::FvmInstalledVersions,
                fvm_reading::installed_versions,
                machine,
            ),
            flutter_default_link: read_fvm(
                fvm_is_needed,
                ReadInvocation::FvmContext,
                fvm_reading::default_link,
                machine,
            ),
            newest_flutter: read_fvm(
                newest_flutter_is_needed,
                ReadInvocation::FvmNewestStableRelease,
                fvm_reading::newest_stable_release,
                machine,
            ),
            workspaces,
            own_copies,
            marked_folders,
            releases,
            newest_crates,
            dart_mirrors: match dart_is_needed && machine.tool_is_present(Tool::Dart) {
                false => SourceReading::NotRequested(ReadSource::DartMirrors),
                true => match machine.read_dart_mirrors() {
                    Ok(mirrors) => SourceReading::Read(mirrors),
                    Err(failure) => {
                        SourceReading::Unreadable(UnreadableReason::read_failed(failure))
                    }
                },
            },
            search_path: match search_path_is_needed {
                false => SourceReading::NotRequested(ReadSource::SearchPath),
                true => match machine.read_search_path() {
                    Ok(reading) => SourceReading::Read(reading),
                    Err(failure) => {
                        SourceReading::Unreadable(UnreadableReason::read_failed(failure))
                    }
                },
            },
            sign_ins: sign_ins.clone(),
        }
    }

    // ADR 0060
    pub fn declared_clones(&self) -> BTreeSet<CloneName> {
        self.workspaces
            .keys()
            .filter_map(|clone_directory| CloneName::of(clone_directory))
            .collect()
    }

    pub fn sign_in_of(&self, account: &Account) -> Result<Option<&SignIn>, Impediment> {
        self.sign_ins
            .sign_in_of(account)
            .map_err(Impediment::ActualStateUnreadable)
    }

    pub fn search_path(&self) -> Result<&SearchPathReading, Impediment> {
        self.search_path.read()
    }

    /// The version uv reports a tool installed at, or `None` where uv has not installed it.
    ///
    /// ```no_run
    /// # use {configuration::UvToolName, dotfiles_configurator::convergence::SourceReadings};
    /// # fn describe(readings: &SourceReadings) -> String {
    /// match readings.installed_uv_tool(&UvToolName::from("serena-agent")) {
    ///     Ok(Some(version)) => format!("installed at {version}"),
    ///     Ok(None) => "not installed".to_owned(),
    ///     Err(impediment) => impediment.to_string(),
    /// }
    /// # }
    /// ```
    pub fn installed_uv_tool(
        &self,
        name: &UvToolName,
    ) -> Result<Option<UvToolVersion>, Impediment> {
        let listing = self.uv_tools.read()?;
        listed_uv_tool(listing, name)
            .map(|listed| listed.map(|(installed, _)| installed))
            .map_err(Impediment::ActualStateUnreadable)
    }

    /// Whether uv holds a tool pinned to one version, which `uv tool upgrade` leaves in place.
    ///
    /// ```no_run
    /// # use {configuration::UvToolName, dotfiles_configurator::convergence::SourceReadings};
    /// # fn describe(readings: &SourceReadings) -> String {
    /// match readings.uv_tool_is_pinned(&UvToolName::from("serena-agent")) {
    ///     Ok(true) => "pinned".to_owned(),
    ///     Ok(false) => "free to upgrade".to_owned(),
    ///     Err(impediment) => impediment.to_string(),
    /// }
    /// # }
    /// ```
    pub fn uv_tool_is_pinned(&self, name: &UvToolName) -> Result<bool, Impediment> {
        Ok(uv_tool_is_pinned_in(self.uv_tools.read()?, name))
    }

    /// The newer version a tool would be upgraded to, or `None` where no newer one resolves.
    ///
    /// ```no_run
    /// # use {configuration::UvToolName, dotfiles_configurator::convergence::SourceReadings};
    /// # fn describe(readings: &SourceReadings) -> String {
    /// match readings.newer_uv_tool(&UvToolName::from("serena-agent")) {
    ///     Ok(Some(latest)) => format!("{latest} resolves"),
    ///     Ok(None) => "nothing newer resolves".to_owned(),
    ///     Err(impediment) => impediment.to_string(),
    /// }
    /// # }
    /// ```
    pub fn newer_uv_tool(&self, name: &UvToolName) -> Result<Option<UvToolVersion>, Impediment> {
        let listing = self.uv_outdated_tools.read()?;
        match listed_uv_tool(listing, name).map_err(Impediment::ActualStateUnreadable)? {
            None => Ok(None),
            Some((_, Some(latest))) => Ok(Some(latest)),
            Some((_, None)) => Err(Impediment::ActualStateUnreadable(
                UnreadableReason::UvNamesNoNewerVersion { name: name.clone() },
            )),
        }
    }

    /// The latest release of a repository, or the typed absence of one where the repository has
    /// published nothing at all.
    ///
    /// ```no_run
    /// # use {configuration::GitHubRepository, dotfiles_configurator::convergence::SourceReadings};
    /// # fn version_of(readings: &SourceReadings, repository: &GitHubRepository) -> String {
    /// match readings.release_of(repository) {
    ///     Ok(Some(release)) => release.version.to_string(),
    ///     Ok(None) => "nothing published".to_owned(),
    ///     Err(impediment) => impediment.to_string(),
    /// }
    /// # }
    /// ```
    pub fn release_of(
        &self,
        repository: &GitHubRepository,
    ) -> Result<Option<&ReleaseReading>, Impediment> {
        match self.releases.get(repository) {
            Some(reading) => reading.read().map(Option::as_ref),
            None => Err(ReadSource::LatestRelease(repository.clone()).was_not_read()),
        }
    }

    /// The newer version winget would upgrade a package to, or `None` where it offers none.
    ///
    /// ```no_run
    /// # use {configuration::WingetPackageId, dotfiles_configurator::convergence::SourceReadings};
    /// # fn describe(readings: &SourceReadings) -> String {
    /// match readings.winget_upgrade_of(&WingetPackageId::from("jqlang.jq")) {
    ///     Ok(Some(offered)) => format!("winget offers {offered}"),
    ///     Ok(None) => "winget offers nothing newer".to_owned(),
    ///     Err(impediment) => impediment.to_string(),
    /// }
    /// # }
    /// ```
    pub fn winget_upgrade_of(
        &self,
        id: &WingetPackageId,
    ) -> Result<Option<WingetVersion>, Impediment> {
        let listing = match self.winget_upgrades.read()? {
            WingetUpgradeListing::NothingToUpgrade => return Ok(None),
            WingetUpgradeListing::Listed(listing) => listing,
        };

        match winget_row(listing, id.as_ref()).map_err(Impediment::ActualStateUnreadable)? {
            None => Ok(None),
            Some(WingetRow {
                available: Some(offered),
                ..
            }) => Ok(Some(WingetVersion::from(offered))),
            Some(WingetRow {
                available: None, ..
            }) => Err(Impediment::ActualStateUnreadable(
                UnreadableReason::WingetOffersNoVersion { id: id.clone() },
            )),
        }
    }

    pub fn newest_crate(&self, crate_name: &PackageName) -> Result<&CrateVersion, Impediment> {
        match self.newest_crates.get(crate_name) {
            Some(reading) => reading.read(),
            None => Err(ReadSource::CratesIndex(crate_name.clone()).was_not_read()),
        }
    }

    pub fn workspace(
        &self,
        clone_directory: &Path,
    ) -> Result<Option<&WorkspaceReading>, Impediment> {
        match self.workspaces.get(clone_directory) {
            Some(reading) => reading.read().map(Option::as_ref),
            None => Err(ReadSource::CargoWorkspace(clone_directory.to_path_buf()).was_not_read()),
        }
    }

    // ADR 0007
    pub fn resolved_workspace(
        &self,
        clone_directory: &Path,
    ) -> Result<&WorkspaceReading, Impediment> {
        match self.workspace(clone_directory)? {
            Some(reading) => Ok(reading),
            None => Err(Impediment::ActualStateUnreadable(
                UnreadableReason::NoClone {
                    clone_directory: clone_directory.to_path_buf(),
                },
            )),
        }
    }

    // ADR 0063
    pub fn folders_linked_by(
        &self,
        resource: &ResolvedResource,
    ) -> Result<&BTreeSet<PathBuf>, Impediment> {
        let Some(folders) = MarkedFolders::linked_by(resource) else {
            return Err(Impediment::ActualStateUnreadable(
                UnreadableReason::PlacedByNoConfiguration,
            ));
        };
        match self.marked_folders.get(&folders) {
            Some(reading) => reading.read(),
            None => Err(ReadSource::MarkedFolders(folders.source_directory).was_not_read()),
        }
    }

    pub fn cargo_listing(&self) -> &SourceReading<String> {
        &self.cargo_crates
    }

    fn installed_dotnet_tool(
        &self,
        id: &DotnetToolId,
    ) -> Result<Option<DotnetToolVersion>, Impediment> {
        listed_dotnet_tool(self.dotnet_tools.read()?, id).map_err(Impediment::ActualStateUnreadable)
    }

    fn newest_dotnet_tool(&self, id: &DotnetToolId) -> Result<&DotnetToolVersion, Impediment> {
        match self.newest_dotnet_tools.get(id) {
            Some(reading) => reading.read(),
            None => Err(ReadSource::DotnetToolSearch(id.clone()).was_not_read()),
        }
    }

    pub fn wanted_flutter(&self, package: &FlutterSdkPackage) -> Result<WantedFlutter, Impediment> {
        match &package.version {
            PackageCurrency::Exactly(version) => Ok(WantedFlutter::Declared(version.clone())),
            PackageCurrency::Latest => self
                .newest_flutter
                .read()
                .cloned()
                .map(WantedFlutter::NewestStable),
        }
    }

    fn flutter_in_use(&self, machine: &impl ReadMachine) -> Result<FlutterInUse, Impediment> {
        let installations = self.flutter_installations.read()?;
        let Some(target) = machine.link_target(self.flutter_default_link.read()?) else {
            return Ok(FlutterInUse::Nothing);
        };

        Ok(installations
            .iter()
            .find(|installation| paths_are_the_same(&installation.directory, &target, machine))
            .cloned()
            .map_or(FlutterInUse::Elsewhere(target), FlutterInUse::Installation))
    }

    // ADR 0040
    fn own_copies(
        &self,
        clone_directory: &Path,
        crate_name: &PackageName,
    ) -> Result<&BTreeMap<BinaryName, OwnCopy>, Impediment> {
        self.own_copies
            .get(clone_directory)
            .and_then(|members| members.get(crate_name))
            .ok_or_else(|| ReadSource::CargoWorkspace(clone_directory.to_path_buf()).was_not_read())
    }
}

fn read_listing(
    is_needed: bool,
    invocation: ReadInvocation,
    machine: &impl ReadMachine,
) -> SourceReading<String> {
    let tool = invocation.tool();
    if !is_needed || !machine.tool_is_present(tool) {
        return SourceReading::NotRequested(ReadSource::Tool(tool));
    }

    match machine.read(&invocation) {
        Ok(output) if output.exited.succeeded() => SourceReading::Read(output.standard_output),
        Ok(output) => SourceReading::Unreadable(UnreadableReason::ToolFailed {
            tool,
            failure: FailedExit::from(&output),
        }),
        Err(failure) => SourceReading::Unreadable(UnreadableReason::read_failed(failure)),
    }
}

fn read_fvm<Answer>(
    is_needed: bool,
    invocation: ReadInvocation,
    decode: impl FnOnce(&str) -> Result<Answer, serde_json::Error>,
    machine: &impl ReadMachine,
) -> SourceReading<Answer> {
    read_listing(is_needed, invocation.clone(), machine).interpreted(|answer| {
        decode(&answer).map_err(|error| {
            UnreadableReason::read_failed(FvmReadFailure {
                invocation,
                error: Arc::new(error),
            })
        })
    })
}

// ADR 0047
fn read_newest_dotnet_tool(
    id: &DotnetToolId,
    machine: &impl ReadMachine,
) -> SourceReading<DotnetToolVersion> {
    let search = ReadInvocation::DotnetToolSearch { id: id.clone() };
    read_listing(true, search, machine).interpreted(|listing| {
        listed_dotnet_tool(&listing, id)?
            .ok_or_else(|| UnreadableReason::DotnetSearchFindsNoTool { id: id.clone() })
    })
}

// 2026-11-23: what `dotnet tool search` prints in place of its table when nothing matches. .NET SDK
// 10.0.102 on Windows 11.
const DOTNET_FINDS_NO_PACKAGE: &str = "Could not find any results.";

fn names_a_dotnet_version(row: &str) -> bool {
    row.split_whitespace()
        .nth(1)
        .is_some_and(|version| version.starts_with(|first: char| first.is_ascii_digit()))
}

fn listed_dotnet_tool(
    listing: &str,
    id: &DotnetToolId,
) -> Result<Option<DotnetToolVersion>, UnreadableReason> {
    let mut table = listing.lines().skip_while(|line| !line.starts_with('-'));
    if table.next().is_none() {
        let heading = listing.lines().next().unwrap_or_default();
        return absent_unless_unreadable(
            Tool::Dotnet,
            (listing.trim() != DOTNET_FINDS_NO_PACKAGE).then_some(heading),
        );
    }
    let rows: Vec<&str> = table.filter(|row| !row.trim().is_empty()).collect();
    let Some(line) = rows.iter().find(|row| {
        row.split_whitespace()
            .next()
            .is_some_and(|listed| id.is_listed_as(listed))
    }) else {
        return absent_unless_unreadable(
            Tool::Dotnet,
            rows.into_iter().find(|row| !names_a_dotnet_version(row)),
        );
    };

    match line
        .split_whitespace()
        .nth(1)
        .map(DotnetToolVersion::try_from)
    {
        Some(Ok(version)) => Ok(Some(version)),
        Some(Err(_)) | None => Err(UnreadableReason::DotnetListsAnUnreadableVersion {
            id: id.clone(),
            line: line.trim().to_owned(),
        }),
    }
}

fn assess_dotnet_tool(package: &DotnetToolPackage, readings: &SourceReadings) -> Assessment {
    let installed = match readings.installed_dotnet_tool(&package.id) {
        Ok(Some(installed)) => installed,
        Ok(None) => return Assessment::Drifted(DriftReason::DotnetHoldsNothing),
        Err(impediment) => return Assessment::Unassessable(impediment),
    };

    match &package.version {
        PackageCurrency::Exactly(declared) if installed == *declared => Assessment::Converged,
        PackageCurrency::Exactly(declared) => {
            Assessment::Drifted(DriftReason::DotnetAtAnotherVersion {
                installed,
                declared: declared.clone(),
            })
        }
        PackageCurrency::Latest => match readings.newest_dotnet_tool(&package.id) {
            Ok(newest) if installed < *newest => {
                Assessment::Drifted(DriftReason::DotnetBehindNewest {
                    installed,
                    newest: newest.clone(),
                })
            }
            Ok(_) => Assessment::Converged,
            Err(impediment) => Assessment::Unassessable(impediment),
        },
    }
}

// ADR 0061
fn assess_flutter_sdk(
    package: &FlutterSdkPackage,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let drift = readings.wanted_flutter(package).and_then(|wanted| {
        readings
            .flutter_in_use(machine)
            .map(|in_use| wanted.drift_of(in_use))
    });
    match drift {
        Ok(None) => Assessment::Converged,
        Ok(Some(drift)) => Assessment::Drifted(DriftReason::Flutter(drift)),
        Err(impediment) => Assessment::Unassessable(impediment),
    }
}

pub fn assess(
    resource: &ChangeSetResource,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    if let Err(impediment) = readiness(resource, machine, readings) {
        return Assessment::Unassessable(impediment);
    }

    match resource {
        ChangeSetResource::Declared(resource) => assess_declared(resource, machine, readings),
        ChangeSetResource::Member(member) => assess_workspace_member(member, machine, readings),
        #[cfg(target_family = "windows")]
        ChangeSetResource::CargoBinariesFirst => assess_cargo_binaries_first(machine),
    }
}

#[cfg(target_family = "windows")]
fn assess_cargo_binaries_first(machine: &impl ReadMachine) -> Assessment {
    let directory = machine.cargo_binaries_directory();
    let reading = match machine.read_machine_search_path() {
        Ok(reading) => reading,
        Err(failure) => {
            return Assessment::Unassessable(Impediment::ActualStateUnreadable(
                UnreadableReason::read_failed(failure),
            ));
        }
    };

    match reading.place_of(&directory) {
        SearchPathPlace::First => Assessment::Converged,
        SearchPathPlace::Later => {
            Assessment::Drifted(DriftReason::NotFirstOnSearchPath { directory })
        }
        SearchPathPlace::Absent => Assessment::Drifted(DriftReason::NotOnSearchPath { directory }),
    }
}

fn assess_declared(
    resource: &ResolvedResource,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    match resource.declared() {
        Resource::Repository(clone) => match resource.clone_directory(&clone.repository) {
            Some(clone_directory) => assess_repository(clone, &clone_directory, machine),
            None => placed_by_no_configuration(),
        },
        Resource::Application(Application::Installer(installer)) => {
            assess_installer(installer, machine)
        }
        Resource::Application(Application::ReleasedBinary(binary)) => {
            assess_released_binary(binary, machine, readings)
        }
        Resource::Package(Package::Winget(package)) => {
            assess_winget_package(package, machine, readings)
        }
        Resource::Package(Package::UvTool(package)) => assess_uv_tool(package, readings),
        Resource::Package(Package::DotnetTool(package)) => assess_dotnet_tool(package, readings),
        Resource::Package(Package::Dart(package)) => {
            assess_dart_package(package, machine, readings)
        }
        Resource::Package(Package::Fvm(package)) => assess_flutter_sdk(package, machine, readings),
        Resource::Package(Package::Cargo(package)) => {
            assess_declared_cargo_package(package, machine, readings)
        }
        Resource::EnvironmentVariable(EnvironmentVariable::Variable(variable)) => {
            assess_variable(variable, machine)
        }
        Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(entry)) => {
            assess_search_path_entry(entry, resource, machine, readings)
        }
        Resource::Symlink(symlink) => assess_symlink(symlink, resource, machine),
        Resource::DirectoryLinks(_) => match readings.folders_linked_by(resource) {
            Ok(_) => Assessment::Converged,
            Err(impediment) => Assessment::Unassessable(impediment),
        },
        Resource::Registration(Registration::ClaudeMcpServer(server)) => {
            assess_claude_mcp_server(server, machine)
        }
        Resource::Registration(Registration::MachineManifest(manifest)) => {
            assess_machine_manifest(manifest, machine)
        }
        Resource::Command(command) => assess_command(command, machine),
    }
}

// ADR 0004
fn readiness(
    resource: &ChangeSetResource,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Result<(), Impediment> {
    let mut requirements = resource.requirements();
    if let Some(ReadAnswer::As(reached)) = resource.reads_github_as()
        && let Some(sign_in) = readings.sign_in_of(reached.account())?
    {
        requirements.push(Requirement::SignedIn {
            estate: sign_in.estate.clone(),
            account: sign_in.account.clone(),
        });
    }
    for requirement in requirements {
        if !requirement_is_met(&requirement, machine, readings)? {
            return Err(Impediment::Absent(requirement));
        }
    }
    Ok(())
}

fn requirement_is_met(
    requirement: &Requirement,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Result<bool, Impediment> {
    match requirement {
        Requirement::Tool(tool) => Ok(machine.tool_is_present(*tool)),
        Requirement::ClonedRepository {
            clone_directory, ..
        } => Ok(machine.path_exists(&clone_directory.join(".git"))),
        Requirement::CargoBinariesOnSearchPath => Ok(readings
            .search_path()?
            .carries(&machine.cargo_binaries_directory())),
        Requirement::DartBinariesOnSearchPath => Ok(readings
            .search_path()?
            .carries(&machine.dart_locations().binaries())),
        Requirement::SignedIn { account, .. } => Ok(readings
            .sign_in_of(account)?
            .is_some_and(|sign_in| sign_in.standing == SignInStanding::Held)),
    }
}

fn assess_dart_package(
    package: &DartPackage,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let mirrors = match readings.dart_mirrors.read() {
        Ok(mirrors) => mirrors,
        Err(impediment) => return Assessment::Unassessable(impediment),
    };
    match machine.read_dart_package(package, mirrors) {
        Ok(DartReading::Current) => Assessment::Converged,
        Ok(DartReading::Drifted(drift)) => Assessment::Drifted(DriftReason::Dart(drift)),
        Err(failure) => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::read_failed(failure),
        )),
    }
}

fn assess_repository(
    clone: &RepositoryClone,
    clone_directory: &Path,
    machine: &impl ReadMachine,
) -> Assessment {
    if !machine.path_exists(&clone_directory.join(".git")) {
        return Assessment::Drifted(DriftReason::NoClone {
            clone_directory: clone_directory.to_path_buf(),
        });
    }
    if !clone.holds_whole_history() {
        return Assessment::Converged;
    }

    match machine.clone_is_shallow(clone_directory) {
        Ok(false) => Assessment::Converged,
        Ok(true) => Assessment::Drifted(DriftReason::ShallowClone {
            clone_directory: clone_directory.to_path_buf(),
        }),
        Err(failure) => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::read_failed(failure),
        )),
    }
}

fn assess_installer(installer: &Installer, machine: &impl ReadMachine) -> Assessment {
    match machine.check_presence(&installer.presence_check) {
        Ok(Some(answer)) => match installer.presence_check.answered(&answer) {
            Some(candidate) => Assessment::Found(Finding::AnsweredBy(candidate)),
            None => Assessment::Converged,
        },
        Ok(None) => Assessment::Drifted(DriftReason::NotInstalled {
            presence_check: installer.presence_check.clone(),
        }),
        Err(failure) => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::read_failed(failure),
        )),
    }
}

fn assess_released_binary(
    binary: &ReleasedBinary,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let released = match readings.release_of(&binary.repository) {
        Ok(Some(release)) => release,
        Ok(None) => {
            return Assessment::Unassessable(Impediment::ActualStateUnreadable(
                UnreadableReason::NoRelease {
                    repository: binary.repository.clone(),
                },
            ));
        }
        Err(impediment) => return Assessment::Unassessable(impediment),
    };

    let installed_path = binary.path_within(&machine.binaries_directory());
    if !machine.path_exists(&installed_path) {
        return Assessment::Drifted(DriftReason::ReleaseNotInstalled {
            installed_path,
            repository: binary.repository.clone(),
            released: released.version.clone(),
        });
    }

    match installed_version(binary, &installed_path, machine) {
        Err(reason) => Assessment::Unassessable(Impediment::ActualStateUnreadable(reason)),
        Ok(installed) if installed == released.version => Assessment::Converged,
        Ok(installed) => Assessment::Drifted(DriftReason::BehindRelease {
            installed,
            repository: binary.repository.clone(),
            released: released.version.clone(),
        }),
    }
}

fn installed_version(
    binary: &ReleasedBinary,
    installed_path: &Path,
    machine: &impl ReadMachine,
) -> Result<Version, UnreadableReason> {
    let output = machine
        .report_version(installed_path, &binary.version_arguments)
        .map_err(|failure| match failure {
            VersionReportFailure::Refused(failure) => UnreadableReason::VersionRequestFailed {
                invocation: binary.version_invocation(),
                failure,
            },
            VersionReportFailure::NotStarted(_)
            | VersionReportFailure::Unfinished { .. }
            | VersionReportFailure::OutputUnread { .. } => UnreadableReason::read_failed(failure),
        })?;

    binary
        .reported_version(&output.standard_output)
        .map_err(UnreadableReason::VersionUnreported)
}

fn assess_winget_package(
    package: &WingetPackage,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let installed = match installed_winget_package(package, machine, readings) {
        Ok(Some(row)) => row.version,
        Ok(None) => return Assessment::Drifted(DriftReason::WingetHoldsNothing),
        Err(impediment) => return Assessment::Unassessable(impediment),
    };

    match &package.version {
        PackageCurrency::Latest => match readings.winget_upgrade_of(&package.id) {
            Ok(None) => Assessment::Converged,
            Ok(Some(offered)) => {
                Assessment::Drifted(DriftReason::WingetOffersNewer { installed, offered })
            }
            Err(impediment) => Assessment::Unassessable(impediment),
        },
        PackageCurrency::Exactly(declared) => assess_winget_version(declared, &installed),
    }
}

fn assess_winget_version(declared: &WingetVersion, installed: &str) -> Assessment {
    if installed == declared.as_ref() {
        return Assessment::Converged;
    }
    if !installed.starts_with(|character: char| character.is_ascii_digit()) {
        return Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::WingetListsNoOneVersion {
                listed: installed.to_owned(),
            },
        ));
    }

    Assessment::Drifted(DriftReason::WingetAtAnotherVersion {
        installed: installed.to_owned(),
        declared: declared.clone(),
    })
}

fn installed_winget_package(
    package: &WingetPackage,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Result<Option<WingetRow>, Impediment> {
    let listing = readings.winget_packages.read()?;

    match winget_row(listing, package.id.as_ref()).map_err(Impediment::ActualStateUnreadable)? {
        Some(row) => Ok(Some(row)),
        None => winget_package_by_identifier(package, machine),
    }
}

// 2026-09-26: `winget list --id <id> --exact` exits 0x8A150014 and prints this on its standard
// output when nothing installed matches. winget v1.29.380 on Windows 11.
const WINGET_FINDS_NO_PACKAGE: &str = "No installed package found matching input criteria.";

const WINGET_EXITS_FINDING_NO_PACKAGE: Exited = Exited::Code(0x8A15_0014_u32.cast_signed());

fn winget_package_by_identifier(
    package: &WingetPackage,
    machine: &impl ReadMachine,
) -> Result<Option<WingetRow>, Impediment> {
    let invocation = ReadInvocation::WingetPackage {
        id: package.id.clone(),
    };
    let output = machine.read(&invocation).map_err(|failure| {
        Impediment::ActualStateUnreadable(UnreadableReason::read_failed(failure))
    })?;

    if !output.exited.succeeded() {
        return match output.standard_output.trim() == WINGET_FINDS_NO_PACKAGE {
            true => Ok(None),
            false => Err(Impediment::ActualStateUnreadable(
                UnreadableReason::WingetPackageUnasked {
                    id: package.id.clone(),
                    failure: FailedExit::from(&output),
                },
            )),
        };
    }

    winget_row(&output.standard_output, package.id.as_ref())
        .map_err(Impediment::ActualStateUnreadable)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WingetUpgradeListing {
    NothingToUpgrade,
    Listed(String),
}

// 2026-10-06: `winget upgrade --source winget --name <no such package>` exited 0x8A150014 and
// printed the same line `winget list` prints when nothing matches. winget v1.29.380 on Windows 11.
fn read_winget_upgrades(
    is_needed: bool,
    machine: &impl ReadMachine,
) -> SourceReading<WingetUpgradeListing> {
    if !is_needed || !machine.tool_is_present(Tool::Winget) {
        return SourceReading::NotRequested(ReadSource::Tool(Tool::Winget));
    }

    match machine.read(&ReadInvocation::WingetUpgrades) {
        Ok(output) if output.exited.succeeded() => {
            SourceReading::Read(WingetUpgradeListing::Listed(output.standard_output))
        }
        Ok(output)
            if output.exited == WINGET_EXITS_FINDING_NO_PACKAGE
                && output.standard_output.trim() == WINGET_FINDS_NO_PACKAGE =>
        {
            SourceReading::Read(WingetUpgradeListing::NothingToUpgrade)
        }
        Ok(output) => SourceReading::Unreadable(UnreadableReason::WingetUpgradesUnlisted {
            failure: FailedExit::from(&output),
            standard_output: output.standard_output,
        }),
        Err(failure) => SourceReading::Unreadable(UnreadableReason::read_failed(failure)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WingetRow {
    version: String,
    available: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WingetColumns {
    id: usize,
    version: usize,
    available: Option<usize>,
    source: Option<usize>,
}

impl WingetColumns {
    fn headed_by(line: &str) -> Option<Self> {
        let characters_before = |byte: usize| line[..byte].chars().count();
        let name = line.find("Name")?;
        if !line[name..]
            .split_whitespace()
            .take(3)
            .eq(["Name", "Id", "Version"])
        {
            return None;
        }
        let id = line[name..].find("Id").map(|offset| name + offset)?;
        let version = line[id..].find("Version").map(|offset| id + offset)?;
        let available = line[version..]
            .find("Available")
            .map(|offset| version + offset);
        let source = line[version..]
            .find("Source")
            .map(|offset| version + offset);
        Some(Self {
            id: characters_before(id),
            version: characters_before(version),
            available: available.map(characters_before),
            source: source.map(characters_before),
        })
    }

    fn cell(line: &str, first: usize, past_last: Option<usize>) -> String {
        let characters = line.chars().skip(first);
        let cell: String = match past_last {
            Some(past_last) => characters.take(past_last.saturating_sub(first)).collect(),
            None => characters.collect(),
        };
        cell.trim().to_owned()
    }
}

const TRUNCATION_MARKER: char = '…';
const NARROWEST_HEADING: &str = "Name Id Version";

fn rules_off_a_heading(line: &str) -> bool {
    let line = line.trim_end();
    line.len() >= NARROWEST_HEADING.len() && line.bytes().all(|byte| byte == b'-')
}

// ADR 0010
fn winget_row(listing: &str, id: &str) -> Result<Option<WingetRow>, UnreadableReason> {
    let mut table = None;
    let mut found = None;
    let mut below_a_heading = false;
    for line in listing.lines() {
        if let Some(columns) = WingetColumns::headed_by(line) {
            table = Some(columns);
            below_a_heading = true;
            continue;
        }
        if rules_off_a_heading(line) && !below_a_heading {
            return Err(UnreadableReason::WingetListsNoIdColumn);
        }
        below_a_heading = false;
        let Some(columns) = table else {
            continue;
        };
        let cell = WingetColumns::cell(line, columns.id, Some(columns.version));

        if cell.contains(TRUNCATION_MARKER) {
            return Err(UnreadableReason::WingetCutAnIdShort);
        }
        if cell == id && found.is_none() {
            let available = columns
                .available
                .map(|available| WingetColumns::cell(line, available, columns.source));
            found = Some(WingetRow {
                version: WingetColumns::cell(
                    line,
                    columns.version,
                    columns.available.or(columns.source),
                ),
                available: available.filter(|offered| !offered.is_empty()),
            });
        }
    }

    match table {
        Some(_) => Ok(found),
        None => Err(UnreadableReason::WingetListsNoIdColumn),
    }
}

fn assess_uv_tool(package: &UvToolPackage, readings: &SourceReadings) -> Assessment {
    let installed = match readings.installed_uv_tool(&package.name) {
        Ok(Some(installed)) => installed,
        Ok(None) => return Assessment::Drifted(DriftReason::UvHoldsNothing),
        Err(impediment) => return Assessment::Unassessable(impediment),
    };

    match &package.version {
        PackageCurrency::Exactly(declared) if installed == *declared => Assessment::Converged,
        PackageCurrency::Exactly(declared) => {
            Assessment::Drifted(DriftReason::UvAtAnotherVersion {
                installed,
                declared: declared.clone(),
            })
        }
        PackageCurrency::Latest => match readings.newer_uv_tool(&package.name) {
            Ok(None) => Assessment::Converged,
            Ok(Some(newest)) => {
                Assessment::Drifted(DriftReason::UvBehindNewest { installed, newest })
            }
            Err(impediment) => Assessment::Unassessable(impediment),
        },
    }
}

const LATEST_MARKER: &str = "[latest: ";

fn uv_tool_line<'listing>(listing: &'listing str, name: &UvToolName) -> Option<&'listing str> {
    listing
        .lines()
        .filter(|line| !line.trim_start().starts_with('-'))
        .find(|line| {
            line.split_whitespace()
                .next()
                .is_some_and(|listed| name.is_listed_as(listed))
        })
}

fn is_a_line_of_uvs(line: &str) -> bool {
    line.trim().is_empty()
        || line.trim_start().starts_with('-')
        || line
            .split_whitespace()
            .nth(1)
            .and_then(|word| word.strip_prefix('v'))
            .is_some_and(|version| !version.is_empty())
}

fn absent_unless_unreadable<T>(
    tool: Tool,
    unreadable: Option<&str>,
) -> Result<Option<T>, UnreadableReason> {
    match unreadable {
        None => Ok(None),
        Some(line) => Err(UnreadableReason::ListsAnUnreadableLine {
            tool,
            line: line.to_owned(),
        }),
    }
}

const PINNED_MARKER: &str = "[required: ==";

fn uv_tool_is_pinned_in(listing: &str, name: &UvToolName) -> bool {
    uv_tool_line(listing, name).is_some_and(|line| line.contains(PINNED_MARKER))
}

// 2026-09-25: `uv tool list` names each tool on a line of its own as `name vX.Y.Z`, with its
// executables beneath as `- executable` lines, and `--outdated` appends `[latest: A.B.C]` to each
// tool it lists. uv 0.10.12 on Windows 11.
fn listed_uv_tool(
    listing: &str,
    name: &UvToolName,
) -> Result<Option<(UvToolVersion, Option<UvToolVersion>)>, UnreadableReason> {
    let Some(line) = uv_tool_line(listing, name) else {
        return absent_unless_unreadable(
            Tool::Uv,
            listing.lines().find(|line| !is_a_line_of_uvs(line)),
        );
    };

    let Some(installed) = line
        .split_whitespace()
        .nth(1)
        .and_then(|word| word.strip_prefix('v'))
        .filter(|version| !version.is_empty())
    else {
        return Err(UnreadableReason::UvListsNoInstalledVersion {
            name: name.clone(),
            line: line.to_owned(),
        });
    };

    let latest = match line.split_once(LATEST_MARKER) {
        None => None,
        Some((_, remainder)) => match remainder.split_once(']') {
            Some((latest, _)) if !latest.trim().is_empty() => {
                Some(UvToolVersion::from(latest.trim()))
            }
            Some(_) | None => {
                return Err(UnreadableReason::UvListsAnUnnamedNewerVersion {
                    name: name.clone(),
                    line: line.to_owned(),
                });
            }
        },
    };

    Ok(Some((UvToolVersion::from(installed), latest)))
}

// ADR 0040
fn assess_workspace_member(
    member: &WorkspaceMember,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let (own_copies, search_path) = match (
        readings.own_copies(&member.clone_directory(), member.crate_name()),
        readings.search_path(),
    ) {
        (Ok(own_copies), Ok(search_path)) => (own_copies, search_path),
        (Err(impediment), _) | (_, Err(impediment)) => {
            return Assessment::Unassessable(impediment);
        }
    };

    judged(own_copies.iter().map(|(binary, own_copy)| {
        (
            binary.clone(),
            own_copy.clone(),
            resolution_of(binary, search_path, machine),
        )
    }))
}

fn assess_declared_cargo_package(
    package: &CargoPackage,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let installed = match readings.cargo_crates.read() {
        Ok(listing) => listing,
        Err(impediment) => return Assessment::Unassessable(impediment),
    };

    let installed = match installed_crates(installed) {
        Ok(installed) => installed,
        Err(unreadable) => {
            return Assessment::Unassessable(Impediment::ActualStateUnreadable(unreadable));
        }
    };

    let Some(actual) = installed
        .into_iter()
        .find(|installed| installed.crate_name == package.crate_name)
    else {
        return Assessment::Drifted(DriftReason::CargoHoldsNothing);
    };

    match (&package.source, &actual.source) {
        (
            CargoSource::Registry {
                version: PackageCurrency::Latest,
            },
            InstalledFrom::Registry,
        ) => match readings.newest_crate(&package.crate_name) {
            Ok(newest) => assess_installed_version(
                &WantedVersion::NewestPublished(newest.clone()),
                &actual.version,
            ),
            Err(impediment) => Assessment::Unassessable(impediment),
        },
        (
            CargoSource::Registry {
                version: PackageCurrency::Exactly(declared),
            },
            InstalledFrom::Registry,
        ) => assess_installed_version(&WantedVersion::Declared(declared.clone()), &actual.version),
        (CargoSource::Path { path }, InstalledFrom::Path(installed_path))
            if paths_are_the_same(path, Path::new(installed_path), machine) =>
        {
            Assessment::Converged
        }
        (_, source) => Assessment::Drifted(DriftReason::CargoInstalledFrom(source.clone())),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WantedVersion {
    Declared(CrateVersion),
    NewestPublished(CrateVersion),
}

impl WantedVersion {
    fn version(&self) -> &CrateVersion {
        match self {
            WantedVersion::Declared(version) | WantedVersion::NewestPublished(version) => version,
        }
    }
}

impl std::fmt::Display for WantedVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WantedVersion::Declared(version) => {
                write!(formatter, "the version declared is {version}")
            }
            WantedVersion::NewestPublished(version) => {
                write!(formatter, "the newest published to crates.io is {version}")
            }
        }
    }
}

fn assess_installed_version(wanted: &WantedVersion, installed: &CrateVersion) -> Assessment {
    match installed == wanted.version() {
        true => Assessment::Converged,
        false => Assessment::Drifted(DriftReason::CargoAtAnotherVersion {
            installed: installed.clone(),
            wanted: wanted.clone(),
        }),
    }
}

fn paths_are_the_same(one: &Path, other: &Path, machine: &impl ReadMachine) -> bool {
    match (machine.canonical_path(one), machine.canonical_path(other)) {
        (Some(one), Some(other)) => one == other,
        _ => one == other,
    }
}

fn assess_variable(variable: &Variable, machine: &impl ReadMachine) -> Assessment {
    match machine.read_environment_variable(&variable.name) {
        Ok(Some(set)) if *set.value() != variable.value => {
            Assessment::Drifted(DriftReason::VariableSetTo(set.value().clone()))
        }
        Ok(Some(set)) if set.leaves_a_reference_unexpanded() => {
            Assessment::Drifted(DriftReason::VariableNeverExpanded(set.value().clone()))
        }
        Ok(Some(_)) => Assessment::Converged,
        Ok(None) => Assessment::Drifted(DriftReason::VariableUnset),
        Err(failure) => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::read_failed(failure),
        )),
    }
}

fn assess_search_path_entry(
    entry: &SearchPathEntry,
    resource: &ResolvedResource,
    machine: &impl ReadMachine,
    readings: &SourceReadings,
) -> Assessment {
    let reading = match readings.search_path() {
        Ok(reading) => reading,
        Err(impediment) => return Assessment::Unassessable(impediment),
    };
    let Some(directory) = search_path_directory(entry, resource, machine) else {
        return placed_by_no_configuration();
    };

    match reading.carries(&directory) {
        true => Assessment::Converged,
        false => Assessment::Drifted(DriftReason::NotOnSearchPath { directory }),
    }
}

// ADR 0010
fn read_as(
    released_from: &mut BTreeMap<GitHubRepository, ReadAnswer>,
    repository: GitHubRepository,
    answer: ReadAnswer,
) {
    let settled = released_from
        .entry(repository)
        .or_insert(ReadAnswer::Anonymous);
    if *settled == ReadAnswer::Anonymous {
        *settled = answer;
    }
}

fn placed_by_no_configuration() -> Assessment {
    Assessment::Unassessable(Impediment::ActualStateUnreadable(
        UnreadableReason::PlacedByNoConfiguration,
    ))
}

fn assess_symlink(
    symlink: &Symlink,
    resource: &ResolvedResource,
    machine: &impl ReadMachine,
) -> Assessment {
    let Some((link_path, source_path)) = symlink_location(symlink, resource, machine) else {
        return placed_by_no_configuration();
    };

    match machine.link_target(&link_path) {
        None if machine.path_exists(&link_path) => {
            Assessment::Drifted(DriftReason::NotALink { link_path })
        }
        None => Assessment::Drifted(DriftReason::LinkMissing { link_path }),
        Some(target) if target == source_path => Assessment::Converged,
        Some(target) => Assessment::Drifted(DriftReason::LinksElsewhere {
            target,
            source_path,
        }),
    }
}

fn assess_machine_manifest(manifest: &RenderedManifest, machine: &impl ReadMachine) -> Assessment {
    match machine.text_file_at(&MachineManifest::path_within(machine.home_directory())) {
        Ok(None) => Assessment::Drifted(DriftReason::NoManifest),
        Ok(Some(held)) if held == manifest.document() => Assessment::Converged,
        Ok(Some(_)) => Assessment::Drifted(DriftReason::ManifestDiffers),
        Err(failure) => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::read_failed(failure),
        )),
    }
}

fn assess_claude_mcp_server(server: &ClaudeMcpServer, machine: &impl ReadMachine) -> Assessment {
    let invocation = ReadInvocation::ClaudeMcpServer {
        name: server.name.clone(),
    };
    let output = match machine.read(&invocation) {
        Ok(output) => output,
        Err(failure) => {
            return Assessment::Unassessable(Impediment::ActualStateUnreadable(
                UnreadableReason::read_failed(failure),
            ));
        }
    };

    if !output.exited.succeeded() {
        return claude_refusal(&output);
    }

    match first_difference(server, &output.standard_output) {
        Ok(None) => Assessment::Converged,
        Ok(Some(difference)) => Assessment::Drifted(DriftReason::Server(difference)),
        Err(unreadable) => Assessment::Unassessable(Impediment::ActualStateUnreadable(unreadable)),
    }
}

fn claude_refusal(output: &CommandOutput) -> Assessment {
    match says_no_such_server(output) {
        true => Assessment::Drifted(DriftReason::NoSuchServer),
        false => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::ToolFailed {
                tool: Tool::Claude,
                failure: FailedExit::from(output),
            },
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerDifference {
    RunsAnotherCommand(String),
    ReportsNoCommand,
    OtherArguments(String),
    NoArguments,
    EnvironmentUnset { key: String },
}

impl std::fmt::Display for ServerDifference {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServerDifference::RunsAnotherCommand(command) => {
                write!(formatter, "registered to run {command}")
            }
            ServerDifference::ReportsNoCommand => {
                formatter.write_str("claude reports no command for it")
            }
            ServerDifference::OtherArguments(registered) => {
                write!(formatter, "registered with the arguments {registered}")
            }
            ServerDifference::NoArguments => formatter.write_str("registered with no arguments"),
            ServerDifference::EnvironmentUnset { key } => {
                write!(formatter, "registered without {key} set as declared")
            }
        }
    }
}

fn first_difference(
    server: &ClaudeMcpServer,
    reported: &str,
) -> Result<Option<ServerDifference>, UnreadableReason> {
    let heading = format!("{}:", server.name);
    if !reported.lines().any(|line| line.trim() == heading) {
        return Err(UnreadableReason::ClaudeReportsNoServerNamed(
            server.name.clone(),
        ));
    }

    let field = |label: &str| {
        reported.lines().find_map(|line| {
            line.trim()
                .strip_prefix(&format!("{label}: "))
                .map(str::to_owned)
        })
    };

    match field("Command") {
        Some(command) if command == server.command => {}
        Some(command) => return Ok(Some(ServerDifference::RunsAnotherCommand(command))),
        None => return Ok(Some(ServerDifference::ReportsNoCommand)),
    }

    // 2026-09-19: `claude mcp get` leaves out the line for a field that does not apply rather
    // than printing it empty — the output for an http server carries no Command and no Args
    // line at all. Claude Code 2.1.278 on Windows 11.
    match field("Args") {
        Some(registered) if registered == server.arguments.join(" ") => {}
        Some(registered) => return Ok(Some(ServerDifference::OtherArguments(registered))),
        None if server.arguments.is_empty() => {}
        None => return Ok(Some(ServerDifference::NoArguments)),
    }

    let unset = server
        .environment
        .iter()
        .find(|(key, value)| {
            !reported
                .lines()
                .any(|line| line.trim() == format!("{key}={value}"))
        })
        .map(|(key, _)| ServerDifference::EnvironmentUnset { key: key.clone() });
    Ok(unset)
}

fn assess_command(command: &Command, machine: &impl ReadMachine) -> Assessment {
    let Some(check) = &command.presence_check else {
        return Assessment::Drifted(DriftReason::NoPresenceCheck);
    };

    match machine.check_presence(check) {
        Ok(Some(_)) => Assessment::Converged,
        Ok(None) => Assessment::Drifted(DriftReason::NotYetDone {
            presence_check: check.clone(),
        }),
        Err(failure) => Assessment::Unassessable(Impediment::ActualStateUnreadable(
            UnreadableReason::read_failed(failure),
        )),
    }
}

#[cfg(test)]
mod tests;
