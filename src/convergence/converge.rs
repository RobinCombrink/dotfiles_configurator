use {
    crate::{
        configuration::{
            Application, ApplicationSource, CargoPackage, CargoSource, ClaudeMcpServer, Command,
            EnvironmentVariable, FlutterSdkPackage, GitHubRepository, Installer, LinkSource,
            MachineManifest, Package, PackageCurrency, Registration, ReleasedBinary,
            RepositoryClone, Resource, Symlink, UvToolPackage, WingetPackage,
        },
        convergence::{Change, SourceReadings, search_path_directory, symlink_location},
        desired_state::{ChangeSetResource, ResolvedResource, WorkspaceMember},
        machine::{
            DisplacingInvocation, Downloaded, HeldReason, MemberInstall, Placement,
            PrivilegeRefusal, Replacement, ReplacingInvocation, ResolvedCargoSource,
            UnmovedProgram, UnmovedPrograms, WorkspaceSource, WriteInvocation, WriteMachine,
            release_reading::{ReleaseAsset, ReleaseReading},
            workspace_reading::MemberReading,
        },
    },
    anyhow::{Context, Result, anyhow, bail},
    estates::ReadAnswer,
    std::path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obstacle {
    Held(HeldReason),
    Refused(PrivilegeRefusal),
}

impl From<HeldReason> for Obstacle {
    fn from(reason: HeldReason) -> Self {
        Obstacle::Held(reason)
    }
}

impl From<PrivilegeRefusal> for Obstacle {
    fn from(refusal: PrivilegeRefusal) -> Self {
        Obstacle::Refused(refusal)
    }
}

impl From<UnmovedPrograms> for Obstacle {
    fn from(programs: UnmovedPrograms) -> Self {
        Obstacle::Held(HeldReason::NotMovedAside(programs))
    }
}

impl From<UnmovedProgram> for Obstacle {
    fn from(program: UnmovedProgram) -> Self {
        Obstacle::from(UnmovedPrograms::from(program))
    }
}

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
            return placed_unless_held(
                &WriteInvocation::InstallDartPackage {
                    package: Box::new(package.clone()),
                },
                machine,
            )
            .await
            .map(Placement::widened);
        }
        Resource::Package(Package::DotnetTool(package)) => {
            return placed_unless_held(
                &WriteInvocation::UpdateDotnetTool {
                    id: package.id.clone(),
                    version: package.version.exact().cloned(),
                },
                machine,
            )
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
        Resource::Registration(Registration::MachineManifest(manifest)) => {
            let path = MachineManifest::path_within(machine.home_directory());
            machine
                .write_text_file(&path, manifest.document())
                .with_context(|| format!("Could not write {}", path.display()))
        }
        Resource::Registration(Registration::ClaudeMcpServer(server)) => {
            converge_claude_mcp_server(server, machine).await
        }
        Resource::Command(command) => converge_command(command, machine).await,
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

fn resolved_release_asset<'readings>(
    installer: &Installer,
    readings: &'readings SourceReadings,
) -> Result<Option<&'readings ReleaseAsset>> {
    let ApplicationSource::GitHubRelease {
        owner,
        repository,
        asset,
    } = &installer.source
    else {
        return Ok(None);
    };

    let repository = GitHubRepository {
        owner: owner.clone(),
        repository: repository.clone(),
    };
    let released = readings
        .release_of(&repository)
        .map_err(|impediment| anyhow!("{impediment}"))?
        .ok_or_else(|| anyhow!("{repository} has published no release"))?;
    let matched = released
        .asset_matching(asset)
        .with_context(|| format!("Could not install {}", installer.name))?;

    Ok(Some(matched))
}

async fn download_installer(
    installer: &Installer,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Downloaded<Installer>> {
    let release_asset = resolved_release_asset(installer, readings)?;
    machine
        .download_installer(installer, release_asset)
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
            released.ok_or_else(|| anyhow!("{} has published no release", binary.repository))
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
    let replacement = machine
        .replace(&ReplacingInvocation::ClaudeMcpServer {
            server: Box::new(server.clone()),
        })
        .await?;

    match replacement {
        Replacement::Replaced => Ok(()),
        Replacement::RemovedButCouldNotAdd { name, cause } => Err(cause.context(format!(
            "The registration claude held for {name} was removed to make way for the declared \
             one, which could not be added, so claude now holds no server under that name"
        ))),
    }
}

async fn converge_winget_package(
    package: &WingetPackage,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<HeldReason>> {
    let invocation = match &package.version {
        PackageCurrency::Exactly(version) => WriteInvocation::InstallWingetPackage {
            id: package.id.clone(),
            version: Some(version.clone()),
        },
        PackageCurrency::Latest => match readings
            .winget_upgrade_of(&package.id)
            .map_err(|impediment| anyhow!("{impediment}"))?
        {
            Some(_) => WriteInvocation::UpgradeWingetPackage {
                id: package.id.clone(),
            },
            None => WriteInvocation::InstallWingetPackage {
                id: package.id.clone(),
                version: None,
            },
        },
    };

    placed_unless_held(&invocation, machine).await
}

async fn placed_unless_held(
    invocation: &WriteInvocation,
    machine: &impl WriteMachine,
) -> Result<Placement<HeldReason>> {
    let output = machine.attempt_write(invocation).await?;
    if output.exited.succeeded() {
        return Ok(Placement::Placed);
    }
    if let Some(reason) = invocation.held_by(&output) {
        return Ok(Placement::Stopped(reason));
    }

    bail!(
        "{} {} failed, {}:\n{}\n{}",
        invocation.tool(),
        invocation.arguments().join(" "),
        output.exited,
        output.standard_output.trim(),
        output.standard_error.trim()
    )
}

// ADR 0061
async fn converge_flutter_sdk(
    package: &FlutterSdkPackage,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<HeldReason>> {
    let wanted = readings
        .wanted_flutter(package)
        .map_err(|impediment| anyhow!("{impediment}"))?;
    let install = WriteInvocation::InstallFlutterSdk {
        version: wanted.version().clone(),
    };

    match placed_unless_held(&install, machine).await? {
        Placement::Placed => {
            let make_global = WriteInvocation::MakeFlutterSdkGlobal {
                version: wanted.version().clone(),
            };
            placed_unless_held(&make_global, machine).await
        }
        stopped @ Placement::Stopped(_) => Ok(stopped),
    }
}

async fn converge_uv_tool(
    package: &UvToolPackage,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<HeldReason>> {
    let installed = readings
        .installed_uv_tool(&package.name)
        .map_err(|impediment| anyhow!("{impediment}"))?;
    let invocation = match (&package.version, installed) {
        (PackageCurrency::Latest, Some(_))
            if readings
                .uv_tool_is_pinned(&package.name)
                .map_err(|impediment| anyhow!("{impediment}"))? =>
        {
            WriteInvocation::ReinstallUvToolAtLatest {
                name: package.name.clone(),
                python: package.python.clone(),
            }
        }
        (PackageCurrency::Latest, Some(_)) => WriteInvocation::UpgradeUvTool {
            name: package.name.clone(),
        },
        (PackageCurrency::Latest, None) => WriteInvocation::InstallUvTool {
            name: package.name.clone(),
            python: package.python.clone(),
            version: None,
        },
        (PackageCurrency::Exactly(version), _) => WriteInvocation::InstallUvTool {
            name: package.name.clone(),
            python: package.python.clone(),
            version: Some(version.clone()),
        },
    };

    machine.write_over_running_images(&invocation).await
}

async fn converge_cargo_package(
    package: &CargoPackage,
    machine: &impl WriteMachine,
) -> Result<Placement<UnmovedProgram>> {
    let source = match &package.source {
        CargoSource::Registry { version } => ResolvedCargoSource::Registry {
            version: version.exact().cloned(),
        },
        CargoSource::Path { path } => ResolvedCargoSource::Path { path: path.clone() },
    };

    machine
        .write_displacing(&DisplacingInvocation::InstallCargoCrate {
            crate_name: package.crate_name.clone(),
            source,
        })
        .await
}

async fn converge_workspace_member(
    member: &WorkspaceMember,
    machine: &impl WriteMachine,
    readings: &SourceReadings,
) -> Result<Placement<UnmovedPrograms>> {
    let repository = member.repository();
    let clone_directory = member.clone_directory();
    let reading = match readings.workspace(&clone_directory) {
        Ok(Some(reading)) => reading,
        Ok(None) => {
            bail!("{repository} has not been cloned, so there is no revision to install from")
        }
        Err(impediment) => bail!(
            "{repository} could not be read, so there is no revision to install from: \
             {impediment}"
        ),
    };
    let crate_name = member.crate_name();
    let Some(MemberReading { directory, .. }) = reading.members.get(crate_name) else {
        bail!(
            "{repository} holds no member {crate_name} at {}",
            reading.revision
        );
    };
    let Some(source) = WorkspaceSource::of(clone_directory.clone(), reading.revision.clone())
    else {
        bail!("{} has no name to build under", clone_directory.display());
    };

    machine
        .install_workspace_member(&MemberInstall {
            source,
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
        match &symlink.source {
            LinkSource::DotfilesRepository(_) => bail!(
                "The dotfiles repository holds nothing at {}",
                source_path.display()
            ),
            LinkSource::DeclaredRepository(within) => bail!(
                "{} holds nothing at {}",
                within.repository,
                source_path.display()
            ),
        }
    }

    machine.create_link(&link_path, &source_path)
}

async fn converge_command(command: &Command, machine: &impl WriteMachine) -> Result<()> {
    let output = machine
        .run_declared_command(command.shell, &command.args)
        .await?;
    match output.exited.succeeded() {
        true => Ok(()),
        false => bail!(
            "`{}` failed, {}:\n{}\n{}",
            command.rendered(),
            output.exited,
            output.standard_output.trim(),
            output.standard_error.trim()
        ),
    }
}
