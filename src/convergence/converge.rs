use {
    crate::{
        convergence::{Change, Obstacle, SourceReadings, search_path_directory, symlink_location},
        desired_state::{ChangeSetResource, ResolvedResource, WorkspaceMember},
        machine::{
            CargoInstall, DartInstall, DotnetToolUpdate, Downloaded, FvmCommand, InstallerDownload,
            MemberInstall, Placement, PrivilegeRefusal, Removal, UnmovedProgram, UnmovedPrograms,
            UvCommand, UvObstacle, WingetCommand, WingetObstacle, WorkspaceSource, WriteMachine,
            release_reading::{NoReleaseSeen, ReleaseReading},
            workspace_reading::MemberReading,
        },
    },
    anyhow::{Context, Result, anyhow, bail},
    configuration::{
        Application, ApplicationSource, CargoPackage, ClaudeMcpServer, EnvironmentVariable,
        FlutterSdkPackage, GitHubRepository, Installer, LinkSource, MachineManifest, McpServerName,
        Package, PackageCurrency, Registration, ReleasedBinary, RepositoryClone, Resource, Symlink,
        UvToolPackage, WingetPackage,
    },
    estates::ReadAnswer,
    std::{
        convert::Infallible,
        fmt::{self, Display},
        path::{Path, PathBuf},
    },
};

pub async fn converge(
    drifted: &Change,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<Obstacle>> {
    let resource = match &drifted.resource {
        ChangeSetResource::Declared(resource) => resource,
        ChangeSetResource::Member(member) => {
            return converge_workspace_member(member, machine, readings)
                .await
                .map(Placement::widened);
        }
        #[cfg(target_family = "windows")]
        ChangeSetResource::CargoBinariesFirst => {
            return machine
                .put_first_on_machine_search_path(&machine.cargo_binaries_directory())
                .map(Placement::widened);
        }
    };
    let closed = match resource.declared() {
        Resource::Package(Package::Cargo(package)) => {
            return converge_cargo_package(package, machine)
                .await
                .map(Placement::widened);
        }
        Resource::Repository(clone) => {
            let (Some(clone_directory), Some(answer)) = (
                resource.clone_directory(&clone.repository),
                resource.reads_github_as(),
            ) else {
                bail!(
                    "{} was added by the run, which clones nothing",
                    clone.repository
                );
            };
            converge_repository(clone, &clone_directory, machine, &answer).await
        }
        Resource::Application(Application::Installer(installer)) => {
            return Download::Installer(installer)
                .fetched(machine, readings)
                .await?
                .installed(machine)
                .await;
        }
        Resource::Application(Application::ReleasedBinary(binary)) => {
            return Download::ReleasedBinary(binary)
                .fetched(machine, readings)
                .await?
                .installed(machine)
                .await;
        }
        Resource::Package(Package::Winget(package)) => {
            return converge_winget_package(package, machine, readings)
                .await
                .map(Placement::widened);
        }
        Resource::Package(Package::UvTool(package)) => {
            return converge_uv_tool(package, machine, readings)
                .await
                .map(Placement::widened);
        }
        Resource::Package(Package::Dart(package)) => {
            return machine
                .install_dart_package(&DartInstall {
                    package: package.clone(),
                })
                .await
                .map(Placement::widened);
        }
        Resource::Package(Package::DotnetTool(package)) => {
            return machine
                .update_dotnet_tool(&DotnetToolUpdate {
                    id: package.id.clone(),
                    version: package.version.exact().cloned(),
                })
                .await
                .map(Placement::widened);
        }
        Resource::Package(Package::Fvm(package)) => {
            return converge_flutter_sdk(package, machine, readings)
                .await
                .map(Placement::widened);
        }
        Resource::EnvironmentVariable(EnvironmentVariable::Variable(variable)) => machine
            .set_environment_variable(&variable.name, &variable.value)
            .with_context(|| format!("Could not set {}", variable.name)),
        Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(entry)) => {
            let Some(directory) = search_path_directory(entry, resource, machine) else {
                bail!("{resource} names a clone the run holds no repositories tree for");
            };
            machine.put_on_search_path(&directory).with_context(|| {
                format!("Could not put {} on the search path", directory.display())
            })
        }
        Resource::Symlink(symlink) => {
            return converge_symlink(symlink, resource, machine).map(Placement::widened);
        }
        Resource::DirectoryLinks(_) => {
            bail!("{resource} changes nothing itself: each link it resolves to is its own change")
        }
        Resource::Registration(Registration::MachineManifest(manifest)) => {
            let path = MachineManifest::path_within(machine.home_directory());
            machine
                .write_text_file(&path, manifest.document())
                .with_context(|| format!("Could not write {}", path.display()))
        }
        Resource::Registration(Registration::ClaudeMcpServer(server)) => {
            converge_claude_mcp_server(server, machine).await
        }
        Resource::Command(command) => machine.run_declared_command(command.shell_command()).await,
    };

    closed.map(|()| Placement::Placed)
}

#[derive(Debug, Clone, Copy)]
pub enum Download<'resource> {
    Installer(&'resource Installer),
    ReleasedBinary(&'resource ReleasedBinary),
}

#[derive(Debug)]
pub enum Fetched {
    Installer(Downloaded<Installer>),
    ReleasedBinary(Downloaded<ReleasedBinary>),
}

impl<'resource> Download<'resource> {
    pub fn of(resource: &'resource Resource) -> Option<Self> {
        match resource {
            Resource::Application(Application::Installer(installer)) => {
                Some(Download::Installer(installer))
            }
            Resource::Application(Application::ReleasedBinary(binary)) => {
                Some(Download::ReleasedBinary(binary))
            }
            Resource::Repository(_)
            | Resource::Package(_)
            | Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_)
            | Resource::Command(_) => None,
        }
    }

    pub async fn fetched(
        self,
        machine: &impl WriteMachine,
        readings: &SourceReadings,
    ) -> Result<Fetched> {
        match self {
            Download::Installer(installer) => download_installer(installer, machine, readings)
                .await
                .map(Fetched::Installer),
            Download::ReleasedBinary(binary) => download_released_binary(binary, machine, readings)
                .await
                .map(Fetched::ReleasedBinary),
        }
    }
}

impl Fetched {
    pub async fn installed(self, machine: &impl WriteMachine) -> Result<Placement<Obstacle>> {
        match self {
            Fetched::Installer(downloaded) => install_application(downloaded, machine)
                .await
                .map(Placement::widened),
            Fetched::ReleasedBinary(downloaded) => {
                install_released_binary(downloaded, machine).map(Placement::widened)
            }
        }
    }
}

fn resolved_download(
    installer: &Installer,
    readings: &SourceReadings,
) -> Result<InstallerDownload> {
    let (repository, asset) = match &installer.source {
        ApplicationSource::Uri {
            uri,
            installer_file_name,
        } => {
            return Ok(InstallerDownload {
                url: uri.clone(),
                file_name: installer_file_name.clone(),
            });
        }
        ApplicationSource::GitHubRelease {
            owner,
            repository,
            asset,
        } => (
            GitHubRepository {
                owner: owner.clone(),
                repository: repository.clone(),
            },
            asset,
        ),
    };
    let released = readings
        .release_of(&repository)
        .map_err(|impediment| anyhow!("{impediment}"))?
        .ok_or(NoReleaseSeen { repository })?;
    let matched = released
        .asset_matching(asset)
        .with_context(|| format!("Could not install {}", installer.name))?;

    Ok(InstallerDownload {
        url: matched.download_url.clone(),
        file_name: matched.name.clone(),
    })
}

async fn download_installer(
    installer: &Installer,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Downloaded<Installer>> {
    let download = resolved_download(installer, readings)?;
    machine
        .download_installer(installer, &download)
        .await
        .with_context(|| format!("Could not install {}", installer.name))
}

async fn install_application(
    downloaded: Downloaded<Installer>,
    machine: &impl WriteMachine,
) -> Result<Placement<PrivilegeRefusal>> {
    let name = downloaded.declared().name.clone();
    machine
        .install_application(downloaded)
        .await
        .with_context(|| format!("Could not install {name}"))
}

async fn download_released_binary(
    binary: &ReleasedBinary,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Downloaded<ReleasedBinary>> {
    let released = readings
        .release_of(&binary.repository)
        .map_err(|impediment| anyhow!("{impediment}"))
        .and_then(|released| {
            let repository = binary.repository.clone();
            released.ok_or_else(|| NoReleaseSeen { repository }.into())
        })
        .with_context(|| format!("Could not install {}", binary.installed_name()))?;

    download_release(binary, released, machine).await
}

async fn download_release(
    binary: &ReleasedBinary,
    release: &ReleaseReading,
    machine: &impl WriteMachine,
) -> Result<Downloaded<ReleasedBinary>> {
    let asset = release
        .asset_matching(&binary.asset)
        .with_context(|| format!("Could not install {}", binary.installed_name()))?;

    machine
        .download_released_binary(binary, asset)
        .await
        .with_context(|| format!("Could not install {}", binary.installed_name()))
}

fn install_released_binary(
    downloaded: Downloaded<ReleasedBinary>,
    machine: &impl WriteMachine,
) -> Result<Placement<UnmovedProgram>> {
    let installed_name = downloaded.declared().installed_name();
    machine
        .install_released_binary(downloaded)
        .with_context(|| format!("Could not install {installed_name}"))
}

pub async fn install_release(
    binary: &ReleasedBinary,
    release: &ReleaseReading,
    machine: &impl WriteMachine,
) -> Result<Placement<UnmovedProgram>> {
    let downloaded = download_release(binary, release, machine).await?;
    install_released_binary(downloaded, machine)
}

async fn converge_repository(
    clone: &RepositoryClone,
    clone_directory: &Path,
    machine: &impl WriteMachine,
    answer: &ReadAnswer,
) -> Result<()> {
    if machine.path_exists(&clone_directory.join(".git")) {
        return machine
            .deepen_clone(&clone.repository, clone_directory, answer)
            .await;
    }

    machine
        .clone_repository(clone, clone_directory, answer)
        .await
}

async fn converge_claude_mcp_server(
    server: &ClaudeMcpServer,
    machine: &impl WriteMachine,
) -> Result<()> {
    let removal = machine
        .remove_claude_mcp_server(server)
        .await
        .with_context(|| RegistrationNotRemoved {
            server: server.name.clone(),
        })?;

    machine
        .add_claude_mcp_server(server)
        .await
        .map_err(|cause| match removal {
            Removal::NothingHeld => cause,
            Removal::Removed => cause.context(RegistrationLost {
                server: server.name.clone(),
            }),
        })
}

#[derive(Debug, thiserror::Error)]
#[error("claude could not remove {server} to make way for the declared one, which was not added")]
pub struct RegistrationNotRemoved {
    pub server: McpServerName,
}

#[derive(Debug, thiserror::Error)]
#[error(
    "The registration claude held for {server} was removed to make way for the declared one, \
     which could not be added, so claude now holds no server under that name"
)]
pub struct RegistrationLost {
    pub server: McpServerName,
}

async fn converge_winget_package(
    package: &WingetPackage,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<WingetObstacle>> {
    let command = match &package.version {
        PackageCurrency::Exactly(version) => WingetCommand::Install {
            id: package.id.clone(),
            version: Some(version.clone()),
        },
        PackageCurrency::Latest => match readings
            .winget_upgrade_of(&package.id)
            .map_err(|impediment| anyhow!("{impediment}"))?
        {
            Some(_) => WingetCommand::Upgrade {
                id: package.id.clone(),
            },
            None => WingetCommand::Install {
                id: package.id.clone(),
                version: None,
            },
        },
    };

    machine.run_winget(&command).await
}

// ADR 0061
async fn converge_flutter_sdk(
    package: &FlutterSdkPackage,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<Infallible>> {
    let wanted = readings
        .wanted_flutter(package)
        .map_err(|impediment| anyhow!("{impediment}"))?;
    let Placement::Placed = machine
        .run_fvm(&FvmCommand::Install {
            version: wanted.version().clone(),
        })
        .await?;
    machine
        .run_fvm(&FvmCommand::MakeGlobal {
            version: wanted.version().clone(),
        })
        .await
}

async fn converge_uv_tool(
    package: &UvToolPackage,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<UvObstacle>> {
    let installed = readings
        .installed_uv_tool(&package.name)
        .map_err(|impediment| anyhow!("{impediment}"))?;
    let command = match (&package.version, installed) {
        (PackageCurrency::Latest, Some(_))
            if readings
                .uv_tool_is_pinned(&package.name)
                .map_err(|impediment| anyhow!("{impediment}"))? =>
        {
            UvCommand::ReinstallAtLatest {
                name: package.name.clone(),
                python: package.python.clone(),
            }
        }
        (PackageCurrency::Latest, Some(_)) => UvCommand::Upgrade {
            name: package.name.clone(),
        },
        (PackageCurrency::Latest, None) => UvCommand::Install {
            name: package.name.clone(),
            python: package.python.clone(),
            version: None,
        },
        (PackageCurrency::Exactly(version), _) => UvCommand::Install {
            name: package.name.clone(),
            python: package.python.clone(),
            version: Some(version.clone()),
        },
    };

    machine.run_uv(&command).await
}

async fn converge_cargo_package(
    package: &CargoPackage,
    machine: &impl WriteMachine,
) -> Result<Placement<UnmovedProgram>> {
    machine
        .install_cargo_package(&CargoInstall {
            package: package.clone(),
        })
        .await
}

async fn converge_workspace_member(
    member: &WorkspaceMember,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<UnmovedPrograms>> {
    let workspace = member.workspace().source();
    let clone_directory = member.clone_directory();
    let reading = match readings.workspace(&clone_directory) {
        Ok(Some(reading)) => reading,
        Ok(None) => {
            bail!("{workspace} has not been cloned, so there is no revision to install from")
        }
        Err(impediment) => bail!(
            "{} could not be read, so there is no revision to install from: {impediment}",
            workspace.named_with_its_directory()
        ),
    };
    let crate_name = member.crate_name();
    let Some(MemberReading { directory, .. }) = reading.members.get(crate_name) else {
        bail!(
            "{workspace} holds no member {crate_name} at {}",
            reading.revision
        );
    };
    let Some(source) = WorkspaceSource::of(clone_directory, reading.revision.clone()) else {
        bail!(
            "{} has no name to build under",
            workspace.named_with_its_directory()
        );
    };

    machine
        .install_workspace_member(&MemberInstall {
            source,
            profile: member.workspace().profile().cloned(),
            crate_name: crate_name.clone(),
            directory: directory.clone(),
        })
        .await
}

fn converge_symlink(
    symlink: &Symlink,
    resource: &ResolvedResource,
    machine: &impl WriteMachine,
) -> Result<Placement<PrivilegeRefusal>> {
    let Some((link_path, source_path)) = symlink_location(symlink, resource, machine) else {
        bail!("{resource} was added by the run, which holds no files to link to");
    };

    if !machine.path_exists(&source_path) {
        return Err(NothingAtTheSource {
            linked: symlink.source.clone(),
            path: source_path,
        }
        .into());
    }

    machine.create_link(&link_path, &source_path)
}

#[derive(Debug)]
pub struct NothingAtTheSource {
    pub linked: LinkSource,
    pub path: PathBuf,
}

impl Display for NothingAtTheSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.linked {
            LinkSource::DotfilesRepository(_) => formatter.write_str("The dotfiles repository")?,
            LinkSource::DeclaredRepository(within) => write!(formatter, "{}", within.repository)?,
        }
        write!(formatter, " holds nothing at {}", self.path.display())
    }
}

impl std::error::Error for NothingAtTheSource {}
