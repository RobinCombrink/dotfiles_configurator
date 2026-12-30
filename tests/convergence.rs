#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use {
    cucumber::{World, given, then, when},
    declarations::{
        CapturedScreen, dotfiles_repository, manifest_for, named_repository, read_as_two_accounts,
        read_out_of_a_checkout, read_out_of_the_dotfiles_repository, rendered,
        reporting_its_version_in_the_second_word,
    },
    dotfiles_configurator::prerequisite::SigningIn,
    dotfiles_configurator::{
        apply_lock::ApplyLock,
        configuration::{
            Application, ApplicationName, ApplicationSource, AssetPattern, BUILD_GENERATION,
            BinaryName, Candidates, CargoWorkspace, ClaudeMcpServer, CloneDepth, Configuration,
            ConfigurationName, CrateName, CrateVersion, DartPackage, DartReference, DartSource,
            DeclaredNotice, DotnetToolPackage, DotnetToolVersion, EnvironmentVariable, EstateName,
            Estates, GitHubAccount, GitReferenceName, Host, Installer, Labels, LinkSource,
            MachineClass, MachineManifest, McpScope, McpServerName, Migration, Notice,
            OLDEST_READABLE_GENERATION, Package, PackageCurrency, PathInRepository, PresenceCheck,
            PythonInterpreter, RecordedRun, RecordedSource, Registration, RepositoryClone,
            Requirement, Resource, SearchPathDirectory, SearchPathEntry, Selector, Shell, Symlink,
            Tool, UnreportedVersion, UvToolPackage, UvToolVersion, Variable, VariableName,
            VariableValue, WingetVersion, WithinTheRepository, recorded_run_in,
        },
        configuration_source::{AbsoluteDirectory, ConfigurationSource, load_desired_state},
        confirmation::{Confirm, Confirmation, Operator},
        convergence::{
            ApplyOutcome, ChangeSet, DriftReason, Finding, Impediment, UnreadableReason,
            apply::{Enactment, FailureReason, apply},
            assess::{ServerDifference, WantedVersion},
            member_currency::{BinaryDrift, CopyDrift, SearchPathFinding},
            plan,
            source_reading::ReadFailure,
        },
        currency::SelfReplacement,
        desired_state::{ChangeSetResource, DesiredState},
        machine::{
            CommandOutput, ElevatedWork, Exited, FailedExit, HeldReason, OsError, PrivilegeRefusal,
            ReadInvocation, ReadMachine, WriteMachine,
            clone_reading::{BranchDrift, CheckedOut, CloneHold},
            dart_reading::{DartReadFailure, DartReading},
            release_reading::{ReleaseAsset, ReleaseReading},
            workspace_reading::{
                Fingerprint, MemberReading, ObjectHash, Revision, WorkspaceReading,
            },
        },
        newer_build::{Loaded, load_after_updating_if_it_must},
        planned_run::{PlannedRun, ResolvingRun},
        reporting::{RunKind, RunReport},
        source_reader::SourceReaders,
        version::Version,
    },
    fake_machine::{
        CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED, CargoCommand, FakeMachine, LauncherCopy,
        PRIVILEGE_NOT_HELD, TipStanding, commit_behind_the_tip, dotfiles_repository_path,
        filesystem_root, repositories_root, repositories_root_path, tip_on_origin,
    },
    github_owner::Owner,
    machine_manifest_document::{SlotsPerBank, v1::Document},
    reqwest::StatusCode,
    std::{
        cell::Cell,
        collections::{BTreeMap, BTreeSet},
        env, fs,
        num::NonZeroU32,
        path::{Path, PathBuf},
        process,
        str::FromStr,
        sync::atomic::{AtomicUsize, Ordering},
    },
    tempfile::TempDir,
    url::Url,
};

const WORKSPACE_REVISION: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";
const EARLIER_WORKSPACE_REVISION: &str = "1b9e0c1d2f3a4b5c6d7e8f90a1b2c3d4e5f60718";
const UNKNOWN_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";

#[derive(Debug, World)]
#[world(init = Self::new)]
struct MachineWorld {
    machine: FakeMachine,
    resources: Vec<Resource>,
    workspaces: Vec<CargoWorkspace>,
    members: BTreeMap<CrateName, MemberReading>,
    notices: Vec<DeclaredNotice>,
    configurations_come_from_a_repository: bool,
    configurations_are_inside_a_checkout: bool,
    configurations_are_named: SourceNaming,
    files_the_checkout_holds: Vec<PathBuf>,
    estate_files: Vec<(PathBuf, String)>,
    estate_folders_holding_no_file: Vec<PathBuf>,
    links_already_into_the_checkout: Vec<(PathBuf, PathBuf)>,
    checkout: Option<PathBuf>,
    documents: Vec<String>,
    employers_documents: Vec<String>,
    employers_resources: Vec<Resource>,
    stray_file_names: Vec<String>,
    change_set: Option<ChangeSet>,
    second_change_set: Option<ChangeSet>,
    enactment: Option<Enactment>,
    answering: Answering,
    self_replacement: SelfReplacement,
    migrations: Vec<Migration>,
    announcements: Vec<Notice>,
    fingerprint_before: Option<String>,
    loading_error: Option<String>,
    loaded: Option<DesiredState>,
    loaded_after_updating: Option<anyhow::Result<Loaded>>,
    named_sources: Vec<ConfigurationSource>,
    planned_run: Option<PlannedRun>,
    log_directory: TempDir,
    report: Option<RunReport>,
    screen: CapturedScreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceNaming {
    InFull,
    RelativeToTheCheckout,
    FromACheckoutBesideIt,
}

impl MachineWorld {
    fn new() -> Self {
        Self {
            machine: FakeMachine::default(),
            resources: Vec::new(),
            workspaces: Vec::new(),
            members: BTreeMap::new(),
            notices: Vec::new(),
            configurations_come_from_a_repository: false,
            configurations_are_inside_a_checkout: true,
            configurations_are_named: SourceNaming::InFull,
            files_the_checkout_holds: Vec::new(),
            estate_files: Vec::new(),
            estate_folders_holding_no_file: Vec::new(),
            links_already_into_the_checkout: Vec::new(),
            checkout: None,
            documents: Vec::new(),
            employers_documents: Vec::new(),
            employers_resources: Vec::new(),
            stray_file_names: Vec::new(),
            change_set: None,
            second_change_set: None,
            enactment: None,
            answering: Answering::default(),
            self_replacement: SelfReplacement::Available,
            migrations: Vec::new(),
            announcements: Vec::new(),
            fingerprint_before: None,
            loading_error: None,
            loaded: None,
            loaded_after_updating: None,
            named_sources: Vec::new(),
            planned_run: None,
            log_directory: tempfile::tempdir().expect("a directory to write run logs into"),
            report: None,
            screen: CapturedScreen::default(),
        }
    }

    fn open_a_report(&self, kind: RunKind) -> RunReport {
        RunReport::open_showing(self.log_directory.path(), kind, self.screen.showing()).unwrap()
    }

    fn logged_runs(&self) -> usize {
        fs::read_dir(self.log_directory.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "log"))
            .count()
    }

    fn desired_state(&self) -> DesiredState {
        if !self.employers_resources.is_empty() {
            return read_as_two_accounts(self.resources.clone(), self.employers_resources.clone());
        }

        let read = match self.configurations_come_from_a_repository {
            true => read_out_of_the_dotfiles_repository,
            false => read_out_of_a_checkout,
        };
        read(
            self.resources.clone(),
            self.workspaces.clone(),
            self.notices.clone(),
        )
        .also_reporting(self.migrations.clone(), self.announcements.clone())
    }

    fn linked_paths(&self) -> Vec<String> {
        self.loaded
            .as_ref()
            .expect("nothing was loaded")
            .resources
            .iter()
            .filter_map(|resource| match resource.declared() {
                Resource::Symlink(symlink) => Some(symlink.link_path.display().to_string()),
                _ => None,
            })
            .collect()
    }

    fn member(&mut self, crate_name: &str) -> &mut MemberReading {
        self.members
            .get_mut(&CrateName::from(crate_name))
            .expect("the scenario has not said the workspace holds that crate")
    }

    fn publish_workspace(&self) {
        if self.workspaces.is_empty() {
            return;
        }

        self.machine.hold_cargo_workspace(
            dotfiles_repository_path(),
            WorkspaceReading {
                revision: Revision::from(WORKSPACE_REVISION),
                members: self.members.clone(),
            },
        );
    }

    fn change_set(&self) -> &ChangeSet {
        self.change_set
            .as_ref()
            .expect("the scenario has not planned yet")
    }

    fn drift_of(&self, name: &str) -> &DriftReason {
        let change_set = self.change_set();
        change_set
            .changes
            .iter()
            .find(|change| change.resource.to_string().contains(name))
            .map(|change| &change.reason)
            .unwrap_or_else(|| panic!("nothing changes for {name}:\n{change_set}"))
    }

    fn finding_of(&self, name: &str) -> &Finding {
        let change_set = self.change_set();
        change_set
            .found
            .iter()
            .find(|found| found.resource.to_string().contains(name))
            .map(|found| &found.finding)
            .unwrap_or_else(|| panic!("nothing was found for {name}:\n{change_set}"))
    }

    fn impediment_of(&self, name: &str) -> &Impediment {
        let change_set = self.change_set();
        change_set
            .blocked
            .iter()
            .find(|blocked| blocked.resource.to_string().contains(name))
            .map(|blocked| &blocked.impediment)
            .unwrap_or_else(|| panic!("nothing is blocked for {name}:\n{change_set}"))
    }

    fn enactment(&self) -> &Enactment {
        self.enactment
            .as_ref()
            .expect("the scenario has not applied yet")
    }

    fn outcome(&self) -> &ApplyOutcome {
        match self.enactment() {
            Enactment::Enacted(outcome) => outcome,
            Enactment::Declined => panic!("the scenario declined the change set"),
            Enactment::ReplacedItself(_) => {
                panic!("the run was handed to the newer configurator")
            }
        }
    }

    fn was_declined(&self) -> bool {
        match self.enactment() {
            Enactment::Enacted(_) | Enactment::ReplacedItself(_) => false,
            Enactment::Declined => true,
        }
    }

    fn handed_over(&self) -> bool {
        match self.enactment() {
            Enactment::ReplacedItself(_) => true,
            Enactment::Enacted(_) | Enactment::Declined => false,
        }
    }
}

#[derive(Debug)]
struct Answering {
    answer: Answer,
    questions_put: Cell<usize>,
}

#[derive(Debug)]
enum Answer {
    InAdvance(Operator),
    Alice(Confirmation),
}

impl Default for Answering {
    fn default() -> Self {
        Answering::of(Answer::Alice(Confirmation::Proceed))
    }
}

impl Answering {
    fn of(answer: Answer) -> Self {
        Self {
            answer,
            questions_put: Cell::new(0),
        }
    }

    fn declining() -> Self {
        Answering::of(Answer::Alice(Confirmation::Declined))
    }
}

impl Confirm for Answering {
    fn confirmation(&self, question: &str) -> Confirmation {
        self.questions_put.set(self.questions_put.get() + 1);

        match &self.answer {
            Answer::InAdvance(operator) => operator.confirmation(question),
            Answer::Alice(confirmation) => *confirmation,
        }
    }
}

fn application_found_by_its_name_on_the_path(name: &str) -> Application {
    application_checked_by(
        name,
        PresenceCheck::CommandOnPath {
            command: name.to_owned(),
        },
    )
}

fn application_checked_by(name: &str, presence_check: PresenceCheck) -> Application {
    Application::Installer(Installer {
        name: ApplicationName::from(name),
        source: ApplicationSource::Uri {
            uri: Url::parse("https://example.invalid/installer.exe").unwrap(),
            installer_file_name: format!("{name}.exe"),
        },
        presence_check,
    })
}

fn application_installed_from_a_release_of(name: &str, owner_and_name: &str) -> Application {
    let repository = named_repository(owner_and_name);
    Application::Installer(Installer {
        name: ApplicationName::from(name),
        source: ApplicationSource::GitHubRelease {
            owner: repository.owner,
            repository: repository.repository,
            asset: AssetPattern::EndsWith(".zip".to_owned()),
        },
        presence_check: PresenceCheck::CommandOnPath {
            command: name.to_owned(),
        },
    })
}

#[given(expr = "Alice declares the application {string}")]
fn declare_application(world: &mut MachineWorld, name: String) {
    world.resources.push(Resource::Application(
        application_found_by_its_name_on_the_path(&name),
    ));
}

#[given(expr = "Alice declares the application {string} checked by the path {string}")]
fn declare_application_checked_by_a_path(world: &mut MachineWorld, name: String, path: String) {
    declare_application_checked_by_candidates(world, &name, &[path]);
}

#[given(
    expr = "Alice declares the application {string} checked by the paths {string} and {string}"
)]
fn declare_application_checked_by_two_paths(
    world: &mut MachineWorld,
    name: String,
    first: String,
    second: String,
) {
    declare_application_checked_by_candidates(world, &name, &[first, second]);
}

fn declare_application_checked_by_candidates(
    world: &mut MachineWorld,
    name: &str,
    paths: &[String],
) {
    world
        .resources
        .push(Resource::Application(application_checked_by(
            name,
            PresenceCheck::PathExists {
                paths: Candidates::try_from(paths.iter().map(PathBuf::from).collect::<Vec<_>>())
                    .expect("a scenario names at least one candidate"),
            },
        )));
}

#[then(expr = "the change set names {string} as the candidate that answered for {string}")]
fn change_set_names_the_answering_candidate(
    world: &mut MachineWorld,
    candidate: String,
    name: String,
) {
    let finding = world.finding_of(&name);
    let Finding::AnsweredBy(answer) = finding else {
        panic!("{finding:?}");
    };

    assert_eq!(answer.answering, PathBuf::from(candidate));
}

#[given(expr = "{string} is on Alice's machine")]
fn a_path_is_on_alices_machine(world: &mut MachineWorld, path: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&path));
    world.machine.add_own_file(resolved);
}

#[given(expr = "Alice declares the released binary {string} from {string}")]
fn declare_released_binary(world: &mut MachineWorld, entry: String, owner_and_name: String) {
    world
        .resources
        .push(Resource::Application(Application::ReleasedBinary(
            reporting_its_version_in_the_second_word(&entry, &owner_and_name),
        )));
}

#[given(expr = "the latest release of {string} is {string}")]
fn latest_release_is(world: &mut MachineWorld, owner_and_name: String, tag: String) {
    let repository = named_repository(&owner_and_name);
    world.machine.publish_release(
        repository.clone(),
        ReleaseReading {
            version: Version::try_from(tag.as_str()).unwrap(),
            assets: vec![ReleaseAsset {
                name: format!("{}-windows-x86_64.zip", repository.repository),
                download_url: Url::parse("https://example.invalid/release.zip").unwrap(),
            }],
        },
    );
}

#[given(expr = "{string} is installed and reports {string}")]
fn binary_is_installed_reporting(world: &mut MachineWorld, name: String, printed: String) {
    let path = world.machine.binaries_directory().join(&name);
    world.machine.hold_binary(path, printed);
}

#[then(expr = "{string} is installed in the tool directory")]
fn binary_is_installed(world: &mut MachineWorld, name: String) {
    let path = world.machine.binaries_directory().join(&name);

    assert!(
        world.machine.path_exists(&path),
        "nothing is installed at {}",
        path.display()
    );
}

#[then(expr = "{string} reports {string}")]
fn binary_reports(world: &mut MachineWorld, name: String, expected: String) {
    let path = world.machine.binaries_directory().join(&name);
    let printed = world
        .machine
        .binary_reports(&path)
        .unwrap_or_else(|| panic!("nothing is installed at {}", path.display()));

    assert!(printed.contains(&expected), "{name} reports {printed:?}");
}

const A_NEWER_CONFIGURATOR: &str = "10.0.0";

#[given(expr = "a newer configurator than this machine holds has been released")]
fn a_newer_configurator_is_released(world: &mut MachineWorld) {
    world
        .machine
        .publish_a_newer_configurator(A_NEWER_CONFIGURATOR);
}

#[then(expr = "the configurator reports the version of its latest release")]
fn configurator_reports_the_latest_release(world: &mut MachineWorld) {
    let printed = world
        .machine
        .configurator_reports()
        .expect("the configurator is installed in the tool directory");

    assert!(printed.contains(A_NEWER_CONFIGURATOR), "{printed}");
}

#[then(expr = "the configurator still reports the version the machine held")]
fn configurator_still_reports_the_version_held(world: &mut MachineWorld) {
    let printed = world
        .machine
        .configurator_reports()
        .expect("the configurator is installed in the tool directory");

    assert!(
        printed.ends_with(CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED),
        "{printed}"
    );
}

#[given(expr = "Alice's run is being carried on by the build that replaced {string}")]
fn run_carried_on_by_the_build_that_replaced(world: &mut MachineWorld, replaced: String) {
    world.self_replacement = SelfReplacement::Spent {
        replaced: Version::try_from(replaced.as_str()).expect("a version"),
    };
}

#[then(expr = "the rest of the run is handed to the newer configurator")]
fn run_is_handed_to_the_newer_configurator(world: &mut MachineWorld) {
    assert!(
        world.handed_over(),
        "the run was not handed over: {:?}",
        world.enactment()
    );
}

#[then(regex = r"^(.+) is not yet installed on Alice's machine$")]
fn then_application_is_not_yet_installed(world: &mut MachineWorld, name: String) {
    assert!(
        !world
            .machine
            .application_is_installed(&ApplicationName::from(name.as_str()))
    );
}

#[given(expr = "Alice's machine is running the configurator and will not let it be replaced")]
fn configurator_is_running_and_undisplaceable(world: &mut MachineWorld) {
    world.machine.own_binary_is_executing_and_will_not_release();
}

fn declare_winget_package_kept_at(
    world: &mut MachineWorld,
    id: String,
    version: PackageCurrency<WingetVersion>,
) {
    world.resources.push(Resource::Package(
        dotfiles_configurator::configuration::Package::Winget(
            dotfiles_configurator::configuration::WingetPackage {
                id: id.into(),
                version,
            },
        ),
    ));
}

#[given(expr = "Alice declares the winget package {string}")]
fn declare_winget_package(world: &mut MachineWorld, id: String) {
    declare_winget_package_kept_at(world, id, PackageCurrency::Latest);
}

#[given(expr = "Alice declares the winget package {string} at {string}")]
fn declare_pinned_winget_package(world: &mut MachineWorld, id: String, version: String) {
    declare_winget_package_kept_at(world, id, PackageCurrency::Exactly(version.into()));
}

#[given(expr = "winget holds {string} on Alice's machine")]
fn winget_holds_package(world: &mut MachineWorld, id: String) {
    world.machine.install_winget_package(&id.into());
}

#[given(expr = "winget holds {string} at {string} on Alice's machine")]
fn winget_holds_package_at(world: &mut MachineWorld, id: String, version: String) {
    world
        .machine
        .install_winget_package_at(&id.into(), &version.into());
}

#[given(expr = "winget offers {string} at {string}")]
fn winget_offers(world: &mut MachineWorld, id: String, version: String) {
    world
        .machine
        .offer_winget_upgrade(&id.into(), &version.into());
}

#[then(expr = "winget holds {string} at {string} on Alice's machine")]
fn winget_now_holds_package_at(world: &mut MachineWorld, id: String, version: String) {
    assert_eq!(
        world.machine.winget_package_version(&id.into()),
        Some(WingetVersion::from(version))
    );
}

#[given(
    expr = "winget holds {string} on Alice's machine, found only when asked for it by identifier"
)]
fn winget_holds_package_matched_only_by_identifier(world: &mut MachineWorld, id: String) {
    world
        .machine
        .install_winget_package_matched_only_by_identifier(&id.into());
}

#[given(expr = "winget cannot be asked about {string} by identifier on Alice's machine")]
fn winget_cannot_be_asked_by_identifier(world: &mut MachineWorld, id: String) {
    world.machine.answer_reading_with(
        ReadInvocation::WingetPackage { id: id.into() },
        CommandOutput {
            exited: Exited::Code(1),
            standard_output: String::new(),
            standard_error: "Failed when opening source(s); try the 'source reset' command"
                .to_owned(),
        },
    );
}

fn declare_uv_tool(
    world: &mut MachineWorld,
    name: String,
    python: Option<PythonInterpreter>,
    version: PackageCurrency<UvToolVersion>,
) {
    world
        .resources
        .push(Resource::Package(Package::UvTool(UvToolPackage {
            name: name.into(),
            python,
            version,
        })));
}

#[given(expr = "Alice declares the uv tool {string}")]
fn declare_uv_tool_with_any_interpreter(world: &mut MachineWorld, name: String) {
    declare_uv_tool(world, name, None, PackageCurrency::Latest);
}

#[given(expr = "Alice declares the uv tool {string} built with Python {string}")]
fn declare_uv_tool_built_with(world: &mut MachineWorld, name: String, python: String) {
    declare_uv_tool(world, name, Some(python.into()), PackageCurrency::Latest);
}

#[given(expr = "Alice declares the uv tool {string} at {string}")]
fn declare_pinned_uv_tool(world: &mut MachineWorld, name: String, version: String) {
    declare_uv_tool(
        world,
        name,
        None,
        PackageCurrency::Exactly(UvToolVersion::from(version)),
    );
}

#[given(expr = "uv holds {string} at {string} on Alice's machine")]
fn uv_holds_tool(world: &mut MachineWorld, name: String, version: String) {
    world
        .machine
        .install_uv_tool(&name.into(), &UvToolVersion::from(version));
}

#[given(expr = "uv holds {string} pinned at {string} by an earlier declaration on Alice's machine")]
fn uv_holds_pinned_tool(world: &mut MachineWorld, name: String, version: String) {
    world
        .machine
        .install_uv_tool_pinned(&name.into(), &UvToolVersion::from(version));
}

#[given(expr = "the newest version of {string} that resolves is {string}")]
fn newest_uv_tool_version(world: &mut MachineWorld, name: String, version: String) {
    world
        .machine
        .publish_uv_tool(&name.into(), &UvToolVersion::from(version));
}

#[given(expr = "uv cannot reach the index its tools resolve against on Alice's machine")]
fn uv_cannot_reach_its_index(world: &mut MachineWorld) {
    world.machine.make_reading_fail(
        ReadInvocation::UvOutdatedTools,
        "error: Failed to fetch: `https://pypi.org/simple/serena-agent/`",
    );
}

#[then(expr = "uv holds {string} at {string} on Alice's machine")]
fn uv_now_holds_tool(world: &mut MachineWorld, name: String, version: String) {
    assert_eq!(
        world.machine.uv_tool_version(&name.into()),
        Some(UvToolVersion::from(version))
    );
}

#[given(
    expr = "Alice's machine is running the launcher of {string}, which the upgrade leaves unchanged"
)]
fn running_an_unchanged_launcher(world: &mut MachineWorld, name: String) {
    world
        .machine
        .run_uv_tool_launcher(&name.into(), LauncherCopy::Identical);
}

#[given(expr = "Alice's machine is running the launcher of {string}, which the upgrade changes")]
fn running_a_changed_launcher(world: &mut MachineWorld, name: String) {
    world
        .machine
        .run_uv_tool_launcher(&name.into(), LauncherCopy::Differs);
}

#[given(expr = "upgrading {string} fails on Alice's machine")]
fn upgrading_fails(world: &mut MachineWorld, name: String) {
    world.machine.make_uv_tool_upgrade_fail(&name.into());
}

#[then(expr = "uv built {string} with Python {string} on Alice's machine")]
fn uv_built_tool_with(world: &mut MachineWorld, name: String, python: String) {
    assert_eq!(
        world.machine.uv_tool_interpreter(&name.into()),
        Some(PythonInterpreter::from(python))
    );
}

fn dotnet_tool_version(version: &str) -> DotnetToolVersion {
    DotnetToolVersion::try_from(version).expect("a version")
}

fn declare_dotnet_tool(
    world: &mut MachineWorld,
    id: String,
    version: PackageCurrency<DotnetToolVersion>,
) {
    world
        .resources
        .push(Resource::Package(Package::DotnetTool(DotnetToolPackage {
            id: id.into(),
            version,
        })));
}

#[given(expr = "Alice declares the .NET tool {string}")]
fn declare_unversioned_dotnet_tool(world: &mut MachineWorld, id: String) {
    declare_dotnet_tool(world, id, PackageCurrency::Latest);
}

#[given(expr = "Alice declares the .NET tool {string} at {string}")]
fn declare_pinned_dotnet_tool(world: &mut MachineWorld, id: String, version: String) {
    declare_dotnet_tool(
        world,
        id,
        PackageCurrency::Exactly(dotnet_tool_version(&version)),
    );
}

#[given(expr = "dotnet holds {string} at {string} on Alice's machine")]
fn dotnet_holds_tool(world: &mut MachineWorld, id: String, version: String) {
    world
        .machine
        .install_dotnet_tool(&id.into(), &dotnet_tool_version(&version));
}

#[given(expr = "NuGet publishes {string} at {string} at the newest")]
fn nuget_publishes_tool(world: &mut MachineWorld, id: String, version: String) {
    world
        .machine
        .publish_dotnet_tool(&id.into(), &dotnet_tool_version(&version));
}

#[then(expr = "dotnet holds {string} at {string} on Alice's machine")]
fn dotnet_now_holds_tool(world: &mut MachineWorld, id: String, version: String) {
    assert_eq!(
        world.machine.dotnet_tool_version(&id.into()),
        Some(dotnet_tool_version(&version))
    );
}

#[given(expr = "Alice has a configuration declaring the .NET tool {string} at {string}")]
fn configuration_declaring_a_pinned_dotnet_tool(
    world: &mut MachineWorld,
    id: String,
    version: String,
) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "everywhere",
        &format!(
            r#"[{{ "kind": "package", "manager": "dotnet_tool", "id": "{id}",
                   "version": "{version}" }}]"#
        ),
    ));
}

fn declared_mcp_server(name: &str) -> ClaudeMcpServer {
    ClaudeMcpServer {
        name: McpServerName::from(name),
        scope: McpScope::User,
        command: name.to_owned(),
        args: vec!["start-mcp-server".to_owned()],
        environment: BTreeMap::from([("MCP_LOG_LEVEL".to_owned(), "info".to_owned())]),
    }
}

#[given(expr = "Alice declares the claude mcp server {string}")]
fn declare_claude_mcp_server(world: &mut MachineWorld, name: String) {
    world
        .resources
        .push(Resource::Registration(Registration::ClaudeMcpServer(
            declared_mcp_server(&name),
        )));
}

#[given(expr = "claude holds {string} as Alice declared it on Alice's machine")]
fn claude_holds_the_declared_server(world: &mut MachineWorld, name: String) {
    world
        .machine
        .hold_claude_mcp_server(declared_mcp_server(&name));
}

#[given(expr = "claude holds {string} started with {string} on Alice's machine")]
fn claude_holds_a_server_started_with(world: &mut MachineWorld, name: String, arguments: String) {
    world.machine.hold_claude_mcp_server(ClaudeMcpServer {
        args: arguments.split(' ').map(str::to_owned).collect(),
        ..declared_mcp_server(&name)
    });
}

#[given(expr = "claude refuses to add {string} on Alice's machine")]
fn claude_refuses_to_add(world: &mut MachineWorld, name: String) {
    world
        .machine
        .refuse_to_add_claude_mcp_server(&McpServerName::from(name.as_str()));
}

#[then(expr = "claude holds {string} as Alice declared it")]
fn claude_now_holds_the_declared_server(world: &mut MachineWorld, name: String) {
    assert_eq!(
        world
            .machine
            .claude_mcp_server(&McpServerName::from(name.as_str())),
        Some(declared_mcp_server(&name))
    );
}

#[then(expr = "claude holds no server {string}")]
fn claude_holds_no_server(world: &mut MachineWorld, name: String) {
    assert_eq!(
        world
            .machine
            .claude_mcp_server(&McpServerName::from(name.as_str())),
        None
    );
}

impl MachineWorld {
    fn diagnostics_shown(&self) -> String {
        let shown = self.screen.text();
        shown
            .split_once("\ndiagnostics\n")
            .map(|(_, diagnostics)| diagnostics.to_owned())
            .unwrap_or_default()
    }
}

#[then(expr = "the run reports a failure mentioning {string}")]
fn run_reports_a_failure_mentioning(world: &mut MachineWorld, text: String) {
    let diagnostics = world.diagnostics_shown();

    assert!(
        diagnostics.contains(&text),
        "expected a failure mentioning {text:?}, got:\n{}",
        world.screen.text()
    );
}

#[then(expr = "the run reports no failure mentioning {string}")]
fn run_reports_no_failure_mentioning(world: &mut MachineWorld, text: String) {
    let diagnostics = world.diagnostics_shown();

    assert!(
        !diagnostics.contains(&text),
        "expected nothing mentioning {text:?}, got:\n{}",
        world.screen.text()
    );
}

#[given(expr = "Alice declares the notice {string}")]
fn declare_notice(world: &mut MachineWorld, message: String) {
    world.notices.push(DeclaredNotice::from(message.as_str()));
}

#[given(expr = "Alice declares the symlink {string} at {string}")]
fn declare_symlink(world: &mut MachineWorld, source_path: String, link_path: String) {
    world.resources.push(Resource::Symlink(Symlink {
        source: LinkSource::DotfilesRepository(PathBuf::from(source_path)),
        link_path: PathBuf::from(link_path),
    }));
}

#[given(expr = "Alice declares the symlink {string} in {string} at {string}")]
fn declare_symlink_in_a_repository(
    world: &mut MachineWorld,
    path: String,
    owner_and_name: String,
    link_path: String,
) {
    world.resources.push(Resource::Symlink(Symlink {
        source: LinkSource::DeclaredRepository(PathInRepository {
            repository: named_repository(&owner_and_name),
            path: WithinTheRepository::try_from(PathBuf::from(path))
                .expect("a scenario names a path within the repository"),
        }),
        link_path: PathBuf::from(link_path),
    }));
}

#[given(expr = "the clone of {string} holds {string}")]
fn clone_holds(world: &mut MachineWorld, owner_and_name: String, path: String) {
    world
        .machine
        .add_own_file(inside_the_clone_of(&owner_and_name, &path));
}

#[given(expr = "{string} has been cloned on Alice's machine")]
fn repository_has_been_cloned(world: &mut MachineWorld, owner_and_name: String) {
    world
        .machine
        .add_own_file(clone_directory_of(&owner_and_name).join(".git"));
}

#[given(expr = "{string} links to {string} inside the clone of {string}, which no longer holds it")]
fn link_into_a_clone_dangles(
    world: &mut MachineWorld,
    link_path: String,
    held: String,
    owner_and_name: String,
) {
    let link_path = world.machine.resolve_against_home(Path::new(&link_path));
    world
        .machine
        .add_link(link_path, inside_the_clone_of(&owner_and_name, &held));
}

#[then(expr = "the link {string} resolves to {string} inside the clone of {string}")]
fn link_resolves_inside_a_clone(
    world: &mut MachineWorld,
    link_path: String,
    held: String,
    owner_and_name: String,
) {
    let resolved = world.machine.resolve_against_home(Path::new(&link_path));
    assert_eq!(
        world.machine.link_at(&resolved),
        Some(inside_the_clone_of(&owner_and_name, &held))
    );
}

#[given(expr = "Alice's configurations come from the dotfiles repository")]
fn configurations_come_from_a_repository(world: &mut MachineWorld) {
    world.configurations_come_from_a_repository = true;
}

#[given(expr = "Alice declares the command {string} with no presence check")]
fn declare_command_without_check(world: &mut MachineWorld, command: String) {
    world.resources.push(Resource::Command(
        dotfiles_configurator::configuration::Command {
            shell: Shell::Bash,
            args: vec![command],
            presence_check: None,
        },
    ));
}

#[given(
    expr = "Alice's employer's configuration declares the command {string} with no presence check"
)]
fn employers_configuration_declares_a_command(world: &mut MachineWorld, command: String) {
    world.employers_resources.push(Resource::Command(
        dotfiles_configurator::configuration::Command {
            shell: Shell::Bash,
            args: vec![command],
            presence_check: None,
        },
    ));
}

fn output_check(invocation: &str, shell: Shell) -> PresenceCheck {
    PresenceCheck::CommandOutputContains {
        shell,
        args: invocation.split(' ').map(str::to_owned).collect(),
        contains: "ready".to_owned(),
    }
}

#[given(expr = "Alice declares the command {string} checked by the output of {string}")]
fn declare_command_checked_by_output(world: &mut MachineWorld, command: String, check: String) {
    world.resources.push(Resource::Command(
        dotfiles_configurator::configuration::Command {
            shell: Shell::Bash,
            args: vec![command],
            presence_check: Some(output_check(&check, Shell::Bash)),
        },
    ));
}

#[given(expr = "Alice declares the command {string} checked through WSL")]
fn declare_command_checked_through_wsl(world: &mut MachineWorld, command: String) {
    world.resources.push(Resource::Command(
        dotfiles_configurator::configuration::Command {
            shell: Shell::Bash,
            args: vec![command],
            presence_check: Some(output_check("completions --status", Shell::Wsl)),
        },
    ));
}

#[given(expr = "Alice declares the command {string} run in PowerShell with no presence check")]
fn declare_command_run_in_power_shell(world: &mut MachineWorld, command: String) {
    world.resources.push(Resource::Command(
        dotfiles_configurator::configuration::Command {
            shell: Shell::PowerShell,
            args: vec![command],
            presence_check: None,
        },
    ));
}

#[given(expr = "the check {string} already passes on Alice's machine")]
fn the_check_already_passes(world: &mut MachineWorld, invocation: String) {
    world
        .machine
        .answer_presence_check(output_check(&invocation, Shell::Bash), true);
}

#[given(expr = "the check {string} already passes through WSL on Alice's machine")]
fn the_check_already_passes_through_wsl(world: &mut MachineWorld, invocation: String) {
    world
        .machine
        .answer_presence_check(output_check(&invocation, Shell::Wsl), true);
}

#[given(expr = "the check {string} does not pass on Alice's machine")]
fn the_check_does_not_pass(world: &mut MachineWorld, invocation: String) {
    world
        .machine
        .answer_presence_check(output_check(&invocation, Shell::Bash), false);
}

#[given(expr = "the check {string} cannot be run on Alice's machine")]
fn the_check_cannot_be_run(world: &mut MachineWorld, invocation: String) {
    world
        .machine
        .make_presence_check_fail_to_run(output_check(&invocation, Shell::Bash));
}

#[given(expr = "the presence check for {string} cannot be run on Alice's machine")]
fn the_presence_check_for_an_application_cannot_be_run(world: &mut MachineWorld, name: String) {
    world
        .machine
        .make_presence_check_fail_to_run(PresenceCheck::CommandOnPath { command: name });
}

#[given(expr = "{string} cannot be asked for its latest release")]
fn the_latest_release_cannot_be_read(world: &mut MachineWorld, owner_and_name: String) {
    world
        .machine
        .make_release_reading_fail(named_repository(&owner_and_name));
}

#[given(expr = "winget cannot be read on Alice's machine")]
fn winget_cannot_be_read(world: &mut MachineWorld) {
    world.machine.make_reading_fail(
        ReadInvocation::WingetInstalledPackages,
        "winget exited with an error",
    );
}

fn winget_refuses_to_upgrade(world: &mut MachineWorld, id: String, code: u32, said: &str) {
    world.machine.refuse_winget_upgrade(
        &id.into(),
        CommandOutput {
            exited: Exited::Code(code.cast_signed()),
            standard_output: said.to_owned(),
            standard_error: String::new(),
        },
    );
}

#[given(expr = "winget cannot replace {string} while Alice's machine is running it")]
fn winget_cannot_replace_a_running_package(world: &mut MachineWorld, id: String) {
    let said = format!(
        "Starting package install...\nAn unexpected error occurred while executing the \
         command: \nremove: Access is denied.: \"C:\\Users\\Alice\\AppData\\Local\\Microsoft\\\
         WinGet\\Packages\\{id}\\shfmt.exe\"\nInstaller failed with exit code: 0x8a150003 : \
         Executing command failed\n"
    );
    winget_refuses_to_upgrade(world, id, 0x8A15_0052, &said);
}

#[given(expr = "winget refuses to upgrade {string} because its publisher upgrades it")]
fn winget_refuses_to_upgrade_for_its_publisher(world: &mut MachineWorld, id: String) {
    winget_refuses_to_upgrade(
        world,
        id,
        1,
        "The package cannot be upgraded using WinGet\n",
    );
}

#[given(expr = "winget fails to upgrade {string} on Alice's machine")]
fn winget_fails_to_upgrade(world: &mut MachineWorld, id: String) {
    winget_refuses_to_upgrade(
        world,
        id,
        0x8A15_0003,
        "An unexpected error occurred while executing the command: \n",
    );
}

#[given(expr = "winget cannot list what it would upgrade on Alice's machine")]
fn winget_cannot_list_upgrades(world: &mut MachineWorld) {
    world.machine.answer_reading_with(
        ReadInvocation::WingetUpgrades,
        CommandOutput {
            exited: Exited::Code(0x8A15_0003_u32.cast_signed()),
            standard_output: "Failed when searching source: winget\n".to_owned(),
            standard_error: String::new(),
        },
    );
}

#[given(expr = "winget lists its packages without the columns that name them")]
fn winget_lists_without_columns(world: &mut MachineWorld) {
    world.machine.answer_reading_with(
        ReadInvocation::WingetInstalledPackages,
        CommandOutput {
            exited: Exited::Code(0),
            standard_output: "a listing with no header row\n".to_owned(),
            standard_error: String::new(),
        },
    );
}

#[given(regex = r"^(.+) is installed on Alice's machine$")]
fn application_is_installed(world: &mut MachineWorld, name: String) {
    world
        .machine
        .install_application(&ApplicationName::from(name.as_str()));
}

#[given(regex = r"^(.+) is not installed on Alice's machine$")]
fn application_is_not_installed(world: &mut MachineWorld, name: String) {
    let name = ApplicationName::from(name.as_str());
    assert!(
        !world.machine.application_is_installed(&name),
        "{name} is installed on Alice's machine"
    );
}

#[given(regex = r"^installing (.+) fails on Alice's machine$")]
fn installing_fails(world: &mut MachineWorld, name: String) {
    world
        .machine
        .make_installing_fail(&ApplicationName::from(name.as_str()));
}

#[given(regex = r"^installing (.+) reports success without installing anything$")]
fn installing_does_nothing(world: &mut MachineWorld, name: String) {
    world
        .machine
        .make_installing_silently_do_nothing(&ApplicationName::from(name.as_str()));
}

#[given(expr = "Alice already has a file of her own at {string}")]
fn alice_has_her_own_file(world: &mut MachineWorld, path: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&path));
    world.machine.add_own_file(resolved);
}

#[given(expr = "{string} links to {string}, which the dotfiles repository no longer holds")]
fn link_into_the_repository_dangles(world: &mut MachineWorld, link_path: String, held: String) {
    let link_path = world.machine.resolve_against_home(Path::new(&link_path));
    world
        .machine
        .add_link(link_path, dotfiles_repository_path().join(held));
}

#[given(expr = "{string} links to {string}, which the dotfiles repository still holds")]
fn link_into_the_repository_holds(world: &mut MachineWorld, link_path: String, held: String) {
    let link_path = world.machine.resolve_against_home(Path::new(&link_path));
    let target = dotfiles_repository_path().join(held);
    world.machine.add_own_file(target.clone());
    world.machine.add_link(link_path, target);
}

#[given(expr = "{string} links to {string} in Alice's home, which no longer holds it")]
fn link_into_the_home_dangles(world: &mut MachineWorld, link_path: String, held: String) {
    let link_path = world.machine.resolve_against_home(Path::new(&link_path));
    let target = world.machine.resolve_against_home(Path::new(&held));
    world.machine.add_link(link_path, target);
}

#[given(expr = "links refuse to be removed on Alice's machine")]
fn links_refuse_to_be_removed(world: &mut MachineWorld) {
    world.machine.refuse_to_remove_links();
}

#[given(expr = "winget is absent from Alice's machine")]
fn winget_is_absent(world: &mut MachineWorld) {
    world.machine.remove_tool(Tool::Winget);
}

#[given(expr = "git is absent from Alice's machine")]
fn git_is_absent(world: &mut MachineWorld) {
    world.machine.remove_tool(Tool::Git);
}

#[given(expr = "dart is absent from Alice's machine")]
fn dart_is_absent(world: &mut MachineWorld) {
    world.machine.remove_tool(Tool::Dart);
}

#[given(expr = "Alice declares the dart package {string} from {string} of {string} at {string}")]
fn declare_dart_package(
    world: &mut MachineWorld,
    name: String,
    path: String,
    url: String,
    reference: String,
) {
    world
        .resources
        .push(Resource::Package(Package::Dart(DartPackage {
            name: name.into(),
            source: DartSource::Git {
                url: url.into(),
                path: path.into(),
                reference: DartReference::from(reference.as_str()),
            },
        })));
}

#[given(expr = "the directory dart install writes to is on Alice's search path")]
fn dart_binaries_are_on_the_search_path(world: &mut MachineWorld) {
    let directory = world.machine.dart_locations().binaries();
    world.machine.hold_user_search_path_entry(directory);
}

#[given(expr = "dart holds {string} as its reference names it on Alice's machine")]
fn dart_holds_package_currently(world: &mut MachineWorld, name: String) {
    world
        .machine
        .hold_dart_package_reading(&name.into(), Ok(DartReading::Current));
}

fn declared_dart_package(world: &MachineWorld, name: &str) -> DartPackage {
    world
        .resources
        .iter()
        .find_map(|resource| {
            let Resource::Package(Package::Dart(package)) = resource else {
                return None;
            };
            (package.name.as_ref() == name).then(|| package.clone())
        })
        .expect("a scenario declares the dart package it asks about")
}

const ORIGIN_REFUSING_AUTHENTICATION: Exited = Exited::Code(128);
const AUTHENTICATION_FAILED: &str = "Authentication failed";

#[given(expr = "origin cannot be asked about {string} from Alice's machine")]
fn dart_origin_cannot_be_asked(world: &mut MachineWorld, name: String) {
    let DartSource::Git { url, .. } = declared_dart_package(world, &name).source;
    let mirror = world.machine.dart_locations().mirrors().join(&name);
    world.machine.hold_dart_package_reading(
        &name.into(),
        Err(DartReadFailure::OriginUnlisted {
            mirror,
            url,
            failure: FailedExit {
                exited: ORIGIN_REFUSING_AUTHENTICATION,
                standard_error: AUTHENTICATION_FAILED.to_owned(),
            },
        }),
    );
}

#[given(expr = "dart cannot replace {string} while Alice's machine is running it")]
fn dart_cannot_replace_a_running_package(world: &mut MachineWorld, name: String) {
    world.machine.refuse_dart_install(
        &name.into(),
        CommandOutput {
            exited: Exited::Code(255),
            standard_output: String::new(),
            standard_error: "Deletion failed. The application might be in use.\n".to_owned(),
        },
    );
}

#[then(expr = "dart holds {string} as its reference names it on Alice's machine")]
fn dart_now_holds_package_currently(world: &mut MachineWorld, name: String) {
    let declared = declared_dart_package(world, &name);

    assert_eq!(
        world.machine.read_dart_package(&declared).unwrap(),
        DartReading::Current
    );
}

#[given(expr = "wsl is absent from Alice's machine")]
fn wsl_is_absent(world: &mut MachineWorld) {
    world.machine.remove_tool(Tool::Wsl);
}

#[given(expr = "pwsh is absent from Alice's machine")]
fn pwsh_is_absent(world: &mut MachineWorld) {
    world.machine.remove_tool(Tool::PowerShell);
}

#[given(expr = "the dotfiles repository holds {string}")]
fn repository_holds(world: &mut MachineWorld, path: String) {
    world.machine.repository_holds(PathBuf::from(path));
}

#[given(expr = "the dotfiles repository has been cloned on Alice's machine")]
fn dotfiles_repository_is_cloned(world: &mut MachineWorld) {
    world.machine.clone_dotfiles_repository();
}

#[given(expr = "the dotfiles repository has not been cloned on Alice's machine")]
fn dotfiles_repository_is_not_cloned(world: &mut MachineWorld) {
    assert!(
        !world.machine.dotfiles_repository_is_cloned(),
        "the dotfiles repository is cloned on Alice's machine"
    );
}

#[given(expr = "Alice has a configuration declaring version {string}")]
fn configuration_with_version(world: &mut MachineWorld, version: String) {
    world.documents.push(document(&version, "everywhere", "[]"));
}

#[given(expr = "Alice has a configuration declaring a variable named {string}")]
fn configuration_declaring_a_variable_named(world: &mut MachineWorld, name: String) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "everywhere",
        &format!(
            r#"[{{ "kind": "environment_variable", "shape": "variable",
                   "name": "{name}", "value": "C:\\only\\this" }}]"#
        ),
    ));
}

#[given(expr = "Alice has a configuration declaring the cargo package {string} at {string}")]
fn configuration_declaring_a_pinned_cargo_package(
    world: &mut MachineWorld,
    crate_name: String,
    version: String,
) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "everywhere",
        &format!(
            r#"[{{ "kind": "package", "manager": "cargo", "crate_name": "{crate_name}",
                   "source": {{ "source": "registry", "version": "{version}" }} }}]"#
        ),
    ));
}

#[given(expr = "Alice has a configuration for work machines declaring version {string}")]
fn work_configuration_with_version(world: &mut MachineWorld, version: String) {
    world.documents.push(document(&version, "work", "[]"));
}

#[given(expr = "Alice has a configuration declaring a generation beyond this build")]
fn configuration_beyond_this_build(world: &mut MachineWorld) {
    world.documents.push(document(
        &BUILD_GENERATION.stepped_by(1).to_string(),
        "everywhere",
        "[]",
    ));
}

#[given(
    expr = "Alice has a configuration for every machine declaring the generation below this build \
            linking {string} to {string}"
)]
fn configuration_for_every_machine_a_generation_back_linking(
    world: &mut MachineWorld,
    link_path: String,
    source_path: String,
) {
    world
        .documents
        .push(outgoing_document(&symlink(&link_path, &source_path)));
}

fn outgoing_document(resources: &str) -> String {
    format!(
        r#"{{
            "version": "{OLDEST_READABLE_GENERATION}",
            "applies_to": {{}},
            "github_account": "Alice",
            "resources": {resources}
        }}"#
    )
}

#[given(expr = "Alice has a configuration declaring a generation this build has outgrown")]
fn configuration_this_build_has_outgrown(world: &mut MachineWorld) {
    world.documents.push(document(
        &OLDEST_READABLE_GENERATION.stepped_by(-1).to_string(),
        "everywhere",
        "[]",
    ));
}

#[given(expr = "Alice keeps a {string} alongside her configurations")]
fn stray_file_alongside_configurations(world: &mut MachineWorld, file_name: String) {
    world.stray_file_names.push(file_name);
}

#[given(expr = "Alice's checkout holds {string}")]
fn checkout_holds(world: &mut MachineWorld, path: String) {
    world.files_the_checkout_holds.push(PathBuf::from(path));
}

#[given(expr = "the link {string} already resolves to {string} in Alice's checkout")]
fn link_already_into_the_checkout(world: &mut MachineWorld, link_path: String, held: String) {
    world
        .links_already_into_the_checkout
        .push((PathBuf::from(link_path), PathBuf::from(held)));
}

#[given(expr = "the link {string} already resolves to {string} in another checkout")]
fn link_already_into_another_checkout(world: &mut MachineWorld, link_path: String, held: String) {
    world
        .machine
        .create_link(
            &world.machine.resolve_against_home(Path::new(&link_path)),
            &filesystem_root()
                .join("Repositories")
                .join("dotfiles")
                .join(held),
        )
        .expect("the fake machine links wherever it is asked");
}

#[then(
    expr = "the change set names {string} in the dotfiles repository as where the link should \
            resolve"
)]
fn change_set_names_where_the_link_should_resolve(world: &mut MachineWorld, held: String) {
    let reasons: Vec<&DriftReason> = world
        .change_set()
        .changes
        .iter()
        .map(|change| &change.reason)
        .collect();
    let [DriftReason::LinksElsewhere { source_path, .. }] = reasons.as_slice() else {
        panic!("{reasons:?}");
    };

    assert_eq!(source_path, &dotfiles_repository_path().join(held));
}

#[given(expr = "Alice names her configurations relative to the checkout she runs in")]
fn configurations_named_relative_to_the_checkout(world: &mut MachineWorld) {
    world.configurations_are_named = SourceNaming::RelativeToTheCheckout;
}

#[given(expr = "Alice names her configurations from another checkout beside hers")]
fn configurations_named_from_a_checkout_beside_it(world: &mut MachineWorld) {
    world.configurations_are_named = SourceNaming::FromACheckoutBesideIt;
}

#[given(expr = "Alice keeps her configurations outside any checkout")]
fn configurations_outside_any_checkout(world: &mut MachineWorld) {
    world.configurations_are_inside_a_checkout = false;
}

#[given(
    expr = "Alice's employer's repository has a configuration for work machines linking {string} \
            to {string}"
)]
fn employers_configuration_linking(
    world: &mut MachineWorld,
    link_path: String,
    source_path: String,
) {
    world.employers_documents.push(document(
        &BUILD_GENERATION.to_string(),
        "work",
        &symlink(&link_path, &source_path),
    ));
}

#[given(expr = "Alice's employer's configuration declares the repository {string}")]
fn employers_configuration_declares_a_repository(world: &mut MachineWorld, owner_and_name: String) {
    world.employers_resources.push(Resource::Repository(
        named_repository(&owner_and_name).into(),
    ));
}

fn clone_depth(commits: u32) -> CloneDepth {
    CloneDepth::from(NonZeroU32::new(commits).expect("a scenario declares a depth above zero"))
}

#[given(expr = "Alice declares the repository {string}")]
fn declare_repository(world: &mut MachineWorld, owner_and_name: String) {
    world.resources.push(Resource::Repository(
        named_repository(&owner_and_name).into(),
    ));
}

#[given(expr = "Alice declares the repository {string} at a depth of {int}")]
fn declare_repository_at_a_depth(world: &mut MachineWorld, owner_and_name: String, commits: u32) {
    world.resources.push(Resource::Repository(RepositoryClone {
        repository: named_repository(&owner_and_name),
        depth: Some(clone_depth(commits)),
        branch: None,
    }));
}

#[given(expr = "{string} is already cloned on Alice's machine at a depth of {int}")]
fn already_cloned_at_a_depth(world: &mut MachineWorld, owner_and_name: String, commits: u32) {
    world
        .machine
        .hold_shallow_clone(&clone_directory_of(&owner_and_name), clone_depth(commits));
}

fn declare_repository_on(
    world: &mut MachineWorld,
    owner_and_name: &str,
    branch: &str,
    depth: Option<CloneDepth>,
) {
    world.resources.push(Resource::Repository(RepositoryClone {
        repository: named_repository(owner_and_name),
        depth,
        branch: Some(GitReferenceName::from(branch)),
    }));
}

#[given(expr = "Alice declares the repository {string} on the branch {string}")]
fn declare_repository_on_a_branch(
    world: &mut MachineWorld,
    owner_and_name: String,
    branch: String,
) {
    declare_repository_on(world, &owner_and_name, &branch, None);
}

#[given(expr = "Alice declares the repository {string} on the branch {string} at a depth of {int}")]
fn declare_repository_on_a_branch_at_a_depth(
    world: &mut MachineWorld,
    owner_and_name: String,
    branch: String,
    commits: u32,
) {
    declare_repository_on(world, &owner_and_name, &branch, Some(clone_depth(commits)));
}

#[given(expr = "{string} is already cloned on Alice's machine at the tip of {string}")]
fn already_cloned_at_the_tip(world: &mut MachineWorld, owner_and_name: String, branch: String) {
    world.machine.hold_clone_with(
        &clone_directory_of(&owner_and_name),
        CheckedOut::Branch(GitReferenceName::from(branch)),
        TipStanding::AtTheTip,
    );
}

#[given(expr = "{string} is already cloned on Alice's machine behind the tip of {string}")]
fn already_cloned_behind_the_tip(world: &mut MachineWorld, owner_and_name: String, branch: String) {
    world.machine.hold_clone_with(
        &clone_directory_of(&owner_and_name),
        CheckedOut::Branch(GitReferenceName::from(branch)),
        TipStanding::BehindTheTip,
    );
}

#[given(expr = "{string} is already cloned on Alice's machine with no branch checked out")]
fn already_cloned_with_no_branch(world: &mut MachineWorld, owner_and_name: String) {
    world.machine.hold_clone_with(
        &clone_directory_of(&owner_and_name),
        CheckedOut::NoBranch,
        TipStanding::AtTheTip,
    );
}

#[given(expr = "the origin of the clone of {string} does not answer")]
fn origin_does_not_answer(world: &mut MachineWorld, owner_and_name: String) {
    world
        .machine
        .make_origin_unlistable(&clone_directory_of(&owner_and_name));
}

#[given(expr = "the clone of {string} holds uncommitted changes")]
fn clone_holds_uncommitted_changes(world: &mut MachineWorld, owner_and_name: String) {
    let clone_directory = clone_directory_of(&owner_and_name);
    world.machine.hold_unmovable_clone(
        &clone_directory,
        CloneHold::UnfinishedWork(clone_directory.clone()),
    );
}

#[given(expr = "the {string} of the clone of {string} holds a commit found nowhere else")]
fn clone_holds_a_commit_of_its_own(
    world: &mut MachineWorld,
    branch: String,
    owner_and_name: String,
) {
    world.machine.hold_unmovable_clone(
        &clone_directory_of(&owner_and_name),
        commits_only_on(&branch),
    );
}

fn commits_only_on(branch: &str) -> CloneHold {
    CloneHold::CommitsOnlyInTheClone {
        branch: GitReferenceName::from(branch),
        commit: commit_behind_the_tip(),
    }
}

#[then(expr = "the clone of {string} is at the tip of {string}")]
fn clone_is_at_the_tip(world: &mut MachineWorld, owner_and_name: String, branch: String) {
    assert_eq!(
        world
            .machine
            .checked_out_in(&clone_directory_of(&owner_and_name)),
        Some((
            CheckedOut::Branch(GitReferenceName::from(branch)),
            tip_on_origin()
        ))
    );
}

fn hold_of(world: &MachineWorld, owner_and_name: &str) -> CloneHold {
    let reasons: Vec<&HeldReason> = world
        .outcome()
        .held
        .iter()
        .filter(|held| held.resource.to_string().contains(owner_and_name))
        .map(|held| &held.reason)
        .collect();
    let [HeldReason::Clone(hold)] = reasons.as_slice() else {
        panic!("{reasons:?}");
    };
    hold.clone()
}

#[then(expr = "the clone of {string} is reported as held for its uncommitted changes")]
fn clone_is_held_for_its_changes(world: &mut MachineWorld, owner_and_name: String) {
    assert_eq!(
        hold_of(world, &owner_and_name),
        CloneHold::UnfinishedWork(clone_directory_of(&owner_and_name))
    );
}

#[then(expr = "the clone of {string} is reported as held for the commits only its {string} holds")]
fn clone_is_held_for_its_own_commits(
    world: &mut MachineWorld,
    owner_and_name: String,
    branch: String,
) {
    assert_eq!(hold_of(world, &owner_and_name), commits_only_on(&branch));
}

#[then(expr = "the clone of {string} holds its whole history")]
fn clone_holds_its_whole_history(world: &mut MachineWorld, owner_and_name: String) {
    let clone_directory = clone_directory_of(&owner_and_name);

    assert!(world.machine.path_exists(&clone_directory.join(".git")));
    assert_eq!(world.machine.shallow_clone_depth(&clone_directory), None);
}

#[then(expr = "the clone of {string} holds {int} commit(s) of history")]
fn clone_holds_commits_of_history(world: &mut MachineWorld, owner_and_name: String, commits: u32) {
    assert_eq!(
        world
            .machine
            .shallow_clone_depth(&clone_directory_of(&owner_and_name)),
        Some(clone_depth(commits))
    );
}

#[given(
    expr = "Alice's employer's configuration declares the application {string} released by \
            {string}"
)]
fn employers_configuration_declares_an_application(
    world: &mut MachineWorld,
    name: String,
    owner_and_name: String,
) {
    world.employers_resources.push(Resource::Application(
        application_installed_from_a_release_of(&name, &owner_and_name),
    ));
}

#[then(expr = "{string} is cloned as {string}")]
fn repository_is_cloned_as(world: &mut MachineWorld, owner_and_name: String, account: String) {
    assert_eq!(
        world
            .machine
            .account_cloning(&named_repository(&owner_and_name)),
        Some(GitHubAccount::from(account.as_str()))
    );
}

#[then(expr = "{string} is installed as {string}")]
fn application_is_installed_as(world: &mut MachineWorld, name: String, account: String) {
    assert_eq!(
        world
            .machine
            .account_installing(&ApplicationName::from(name.as_str())),
        Some(GitHubAccount::from(account.as_str()))
    );
}

#[given(expr = "Alice has a configuration that declares no machines it is for")]
fn configuration_without_a_context(world: &mut MachineWorld) {
    world.documents.push(format!(
        r#"{{ "version": "{BUILD_GENERATION}", "github_account": "Alice", "resources": [] }}"#
    ));
}

#[given(expr = "Alice has a configuration naming no account to act as")]
fn configuration_without_an_account(world: &mut MachineWorld) {
    world.documents.push(format!(
        r#"{{ "version": "{BUILD_GENERATION}", "applies_to": {{}}, "resources": [] }}"#
    ));
}

#[given(expr = "Alice has a configuration for every machine linking {string} to {string}")]
fn configuration_for_every_machine_linking(
    world: &mut MachineWorld,
    link_path: String,
    source_path: String,
) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "everywhere",
        &symlink(&link_path, &source_path),
    ));
}

#[given(expr = "Alice has a configuration for personal machines linking {string} to {string}")]
fn personal_configuration_linking(
    world: &mut MachineWorld,
    link_path: String,
    source_path: String,
) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "personal",
        &symlink(&link_path, &source_path),
    ));
}

#[given(expr = "Alice has a configuration for work machines linking {string} to {string}")]
fn work_configuration_linking(world: &mut MachineWorld, link_path: String, source_path: String) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "work",
        &symlink(&link_path, &source_path),
    ));
}

fn symlink(link_path: &str, source_path: &str) -> String {
    format!(
        r#"[{{ "kind": "symlink", "source_path": "{source_path}", "link_path": "{link_path}" }}]"#
    )
}

fn link_in_a_repository(link_path: &str, path: &str, owner_and_name: &str) -> String {
    let repository = named_repository(owner_and_name);
    format!(
        r#"{{ "kind": "symlink",
              "source": {{
                  "repository": {{ "owner": "{}", "repository": "{}" }},
                  "path": "{path}"
              }},
              "link_path": "{link_path}" }}"#,
        repository.owner, repository.repository
    )
}

#[given(
    expr = "Alice has a configuration for personal machines declaring {string} and linking \
            {string} to {string} in it"
)]
fn personal_configuration_linking_into_a_declared_repository(
    world: &mut MachineWorld,
    owner_and_name: String,
    link_path: String,
    path: String,
) {
    let repository = named_repository(&owner_and_name);
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "personal",
        &format!(
            r#"[{{ "kind": "repository", "owner": "{}", "repository": "{}" }}, {}]"#,
            repository.owner,
            repository.repository,
            link_in_a_repository(&link_path, &path, &owner_and_name)
        ),
    ));
}

#[given(
    expr = "Alice has a configuration for personal machines linking {string} to {string} in \
            {string}, which it does not declare"
)]
fn personal_configuration_linking_into_an_undeclared_repository(
    world: &mut MachineWorld,
    link_path: String,
    path: String,
    owner_and_name: String,
) {
    world.documents.push(document(
        &BUILD_GENERATION.to_string(),
        "personal",
        &format!(
            "[{}]",
            link_in_a_repository(&link_path, &path, &owner_and_name)
        ),
    ));
}

fn document(version: &str, applies_to: &str, resources: &str) -> String {
    let applies_to = selector_written(applies_to);
    format!(
        r#"{{
            "version": "{version}",
            "applies_to": {applies_to},
            "github_account": "Alice",
            "resources": {resources}
        }}"#
    )
}

fn document_declaring_an_estate(
    applies_to: &str,
    estate: &str,
    workspaces: &str,
    resources: &str,
) -> String {
    document_acting_as_declaring_an_estate("Alice", applies_to, estate, workspaces, resources)
}

fn document_acting_as_declaring_an_estate(
    account: &str,
    applies_to: &str,
    estate: &str,
    workspaces: &str,
    resources: &str,
) -> String {
    let applies_to = selector_written(applies_to);
    format!(
        r#"{{
            "version": "{BUILD_GENERATION}",
            "applies_to": {applies_to},
            "github_account": "{account}",
            "estate": {estate},
            "workspaces": {workspaces},
            "resources": {resources}
        }}"#
    )
}

fn workspace_of(owner_and_name: &str) -> String {
    let repository = named_repository(owner_and_name);
    format!(
        r#"[{{ "repository": {{ "owner": "{}", "repository": "{}" }} }}]"#,
        repository.owner, repository.repository
    )
}

fn estate_in_its_folder(estate: &str) -> String {
    format!(r#"{{ "name": "{estate}", "folder": "estates/{estate}" }}"#)
}

#[given(expr = "Alice has a configuration for every machine declaring the estate {string}")]
fn every_machine_declaring_an_estate(world: &mut MachineWorld, estate: String) {
    world.documents.push(document_declaring_an_estate(
        "everywhere",
        &estate_in_its_folder(&estate),
        "[]",
        "[]",
    ));
}

#[given(expr = "the estate {string} keys the owners {string}")]
fn estate_keys_the_owners(world: &mut MachineWorld, estate: String, owners: String) {
    let keyed: Vec<String> = owners
        .split(',')
        .map(|owner| format!(r#""{}": {{}}"#, owner.trim()))
        .collect();
    world.estate_files.push((
        PathBuf::from("estates").join(&estate),
        format!(r#"{{ "owners": {{ {} }} }}"#, keyed.join(", ")),
    ));
}

#[given(expr = "the estate {string} has a folder holding no estate file")]
fn estate_folder_holds_no_file(world: &mut MachineWorld, estate: String) {
    world
        .estate_folders_holding_no_file
        .push(PathBuf::from("estates").join(&estate));
}

#[given(expr = "the estate {string} is written as {string}")]
fn estate_is_written_as(world: &mut MachineWorld, estate: String, contents: String) {
    world
        .estate_files
        .push((PathBuf::from("estates").join(&estate), contents));
}

#[given(
    expr = "Alice has a configuration for every machine declaring the estate {string} and building \
            the workspace {string}"
)]
fn every_machine_declaring_an_estate_building(
    world: &mut MachineWorld,
    estate: String,
    workspace: String,
) {
    world.documents.push(document_declaring_an_estate(
        "everywhere",
        &estate_in_its_folder(&estate),
        &workspace_of(&workspace),
        "[]",
    ));
}

#[given(
    expr = "Alice has a configuration for every machine declaring the estate {string} and cloning \
            {string}"
)]
fn every_machine_declaring_an_estate_cloning(
    world: &mut MachineWorld,
    estate: String,
    cloned: String,
) {
    let repository = named_repository(&cloned);
    world.documents.push(document_declaring_an_estate(
        "everywhere",
        &estate_in_its_folder(&estate),
        "[]",
        &format!(
            r#"[{{ "kind": "repository", "owner": "{}", "repository": "{}" }}]"#,
            repository.owner, repository.repository
        ),
    ));
}

#[given(expr = "Alice has a configuration for personal machines declaring the estate {string}")]
fn personal_declaring_an_estate(world: &mut MachineWorld, estate: String) {
    world.documents.push(document_declaring_an_estate(
        "personal",
        &estate_in_its_folder(&estate),
        "[]",
        "[]",
    ));
}

#[given(
    expr = "Alice has a configuration for personal machines acting as {string}, declaring the \
            estate {string}"
)]
fn personal_acting_as_declaring_an_estate(
    world: &mut MachineWorld,
    account: String,
    estate: String,
) {
    world.documents.push(document_acting_as_declaring_an_estate(
        &account,
        "personal",
        &estate_in_its_folder(&estate),
        "[]",
        "[]",
    ));
}

impl MachineWorld {
    fn loaded_manifest(&self) -> String {
        let loaded = self.loaded.as_ref().expect("a desired state was loaded");
        loaded
            .resources
            .iter()
            .find_map(|resource| match resource.declared() {
                Resource::Registration(Registration::MachineManifest(manifest)) => {
                    Some(manifest.document().to_owned())
                }
                _ => None,
            })
            .expect("every desired state carries the machine manifest")
    }

    fn loaded_estates(&self) -> Estates {
        serde_json::from_str::<Document>(&self.loaded_manifest())
            .expect("a manifest decodes whole")
            .machine
            .estates
    }
}

#[then(expr = "the machine's manifest records a personal machine reading the sources Alice named")]
fn manifest_records_the_run(world: &mut MachineWorld) {
    let named: Vec<RecordedSource> = world
        .named_sources
        .iter()
        .map(ConfigurationSource::recorded)
        .collect();

    assert_eq!(
        recorded_run_in(&world.loaded_manifest()).expect("a manifest records its run"),
        RecordedRun {
            class: MachineClass::Personal,
            configuration_sources: named,
        }
    );
}

#[then(expr = "the machine's manifest places {string} in the estate {string}")]
fn manifest_places_owner_in_estate(world: &mut MachineWorld, owner: String, estate: String) {
    let estates = world.loaded_estates();
    let placed = estates.estate_of(&Owner::try_from(owner.as_str()).expect("an owner"));

    assert_eq!(
        placed,
        Some(&EstateName::try_from(estate.as_str()).unwrap()),
        "expected {owner} in the estate {estate}, got {estates:?}"
    );
}

#[then(expr = "the machine's manifest places {string} in no estate")]
fn manifest_places_owner_in_no_estate(world: &mut MachineWorld, owner: String) {
    let estates = world.loaded_estates();

    assert_eq!(
        estates.estate_of(&Owner::try_from(owner.as_str()).expect("an owner")),
        None,
        "expected {owner} in no estate, got {estates:?}"
    );
}

#[then(expr = "the machine's manifest answers for {string} as the account {string}")]
fn manifest_answers_for_owner_as_account(world: &mut MachineWorld, owner: String, account: String) {
    let estates = world.loaded_estates();

    assert_eq!(
        estates
            .account_of(&Owner::try_from(owner.as_str()).expect("an owner"))
            .map(machine_manifest_document::v1::Account::as_declared),
        Some(account.as_str()),
        "expected {owner} answered for as {account}, got {estates:?}"
    );
}

#[then(expr = "the machine's manifest names no estate")]
fn manifest_names_no_estate(world: &mut MachineWorld) {
    let estates = world.loaded_estates();

    assert!(estates.is_empty(), "{estates:?}");
}

fn document_giving_each_bank(applies_to: &str, slots: u64) -> String {
    let applies_to = selector_written(applies_to);
    format!(
        r#"{{
            "version": "{BUILD_GENERATION}",
            "applies_to": {applies_to},
            "github_account": "Alice",
            "slots_per_bank": {slots},
            "resources": []
        }}"#
    )
}

fn slots_per_bank_of(count: u64) -> SlotsPerBank {
    SlotsPerBank::try_from(count).expect("a bank size the manifest can hold")
}

fn slots_per_bank_in(manifest: &str) -> Option<SlotsPerBank> {
    serde_json::from_str::<Document>(manifest)
        .expect("a manifest decodes whole")
        .machine
        .slots_per_bank
}

#[given(expr = "Alice has a configuration for every machine giving each bank {int} slots")]
fn every_machine_giving_each_bank(world: &mut MachineWorld, slots: u64) {
    world
        .documents
        .push(document_giving_each_bank("everywhere", slots));
}

#[given(expr = "Alice has a configuration for personal machines giving each bank {int} slots")]
fn personal_giving_each_bank(world: &mut MachineWorld, slots: u64) {
    world
        .documents
        .push(document_giving_each_bank("personal", slots));
}

#[then(expr = "the machine's manifest gives each bank {int} slots")]
fn manifest_gives_each_bank(world: &mut MachineWorld, slots: u64) {
    assert_eq!(
        slots_per_bank_in(&world.loaded_manifest()),
        Some(slots_per_bank_of(slots))
    );
}

#[then(expr = "Alice's machine holds a manifest giving each bank {int} slots")]
fn machine_holds_a_manifest_giving_each_bank(world: &mut MachineWorld, slots: u64) {
    let held = world
        .machine
        .machine_manifest()
        .expect("the machine holds a manifest");

    assert_eq!(slots_per_bank_in(&held), Some(slots_per_bank_of(slots)));
}

#[given(expr = "Alice declares the cargo package {string}")]
fn declare_cargo_package(world: &mut MachineWorld, crate_name: String) {
    world.resources.push(Resource::Package(
        dotfiles_configurator::configuration::Package::Cargo(
            dotfiles_configurator::configuration::CargoPackage {
                crate_name: CrateName::from(crate_name.as_str()),
                source: dotfiles_configurator::configuration::CargoSource::Registry {
                    version: PackageCurrency::Latest,
                },
            },
        ),
    ));
}

#[given(expr = "Alice declares the cargo package {string} at {string}")]
fn declare_pinned_cargo_package(world: &mut MachineWorld, crate_name: String, version: String) {
    world.resources.push(Resource::Package(
        dotfiles_configurator::configuration::Package::Cargo(
            dotfiles_configurator::configuration::CargoPackage {
                crate_name: CrateName::from(crate_name.as_str()),
                source: dotfiles_configurator::configuration::CargoSource::Registry {
                    version: PackageCurrency::Exactly(
                        CrateVersion::try_from(version.as_str()).expect("a version"),
                    ),
                },
            },
        ),
    ));
}

#[given(expr = "cargo holds {string} at {string} on Alice's machine")]
fn cargo_holds_crate(world: &mut MachineWorld, crate_name: String, version: String) {
    world.machine.install_registry_crate(
        &CrateName::from(crate_name.as_str()),
        &CrateVersion::try_from(version.as_str()).expect("a version"),
    );
}

#[given(expr = "crates.io publishes {string} at {string} at the newest")]
fn crates_io_publishes(world: &mut MachineWorld, crate_name: String, version: String) {
    world.machine.publish_crate(
        &CrateName::from(crate_name.as_str()),
        &CrateVersion::try_from(version.as_str()).expect("a version"),
    );
}

#[given(expr = "crates.io refuses to list {string} to Alice's machine with status {int}")]
fn crates_io_refuses_to_list(world: &mut MachineWorld, name: String, status: u16) {
    world.machine.make_crates_io_refuse_to_list(
        CrateName::from(name.as_str()),
        StatusCode::from_u16(status).expect("an HTTP status"),
    );
}

#[then(expr = "cargo holds {string} at {string} on Alice's machine")]
fn cargo_now_holds_crate(world: &mut MachineWorld, crate_name: String, version: String) {
    assert_eq!(
        world
            .machine
            .registry_crate_version(&CrateName::from(crate_name.as_str())),
        Some(CrateVersion::try_from(version.as_str()).expect("a version"))
    );
}

#[given(expr = "Alice declares the cargo workspace in the dotfiles repository")]
fn declare_cargo_workspace(world: &mut MachineWorld) {
    world.workspaces.push(CargoWorkspace {
        repository: dotfiles_repository(),
    });
}

#[given(expr = "the workspace holds the crate {string}")]
fn workspace_holds_crate(world: &mut MachineWorld, crate_name: String) {
    world.members.insert(
        CrateName::from(crate_name.as_str()),
        MemberReading {
            desired: content_named("what the workspace holds now"),
            binaries: BTreeSet::from([
                BinaryName::try_from(crate_name.as_str()).expect("a binary name")
            ]),
        },
    );
}

#[given(expr = "the crate {string} declares the binary {string}")]
fn crate_declares_binary(world: &mut MachineWorld, crate_name: String, binary_name: String) {
    world
        .member(&crate_name)
        .binaries
        .insert(BinaryName::try_from(binary_name.as_str()).expect("a binary name"));
}

fn built_from(world: &mut MachineWorld, crate_name: &str, revision: &str) {
    let binaries = world.member(crate_name).binaries.clone();
    for binary in binaries {
        world
            .machine
            .hold_cargo_binary(binary.as_ref(), format!("{binary} {revision}\n"));
    }
}

#[given(expr = "cargo installed {string} from the content the workspace holds now")]
fn installed_from_current_content(world: &mut MachineWorld, crate_name: String) {
    built_from(world, &crate_name, WORKSPACE_REVISION);
}

#[given(expr = "the binary {string} of {string} is gone from where cargo installs it")]
fn binary_is_gone(world: &mut MachineWorld, binary_name: String, crate_name: String) {
    world
        .member(&crate_name)
        .binaries
        .insert(BinaryName::try_from(binary_name.as_str()).expect("a binary name"));
    world.machine.remove_cargo_binary(&binary_name);
}

#[given(expr = "the binary {string} of {string} reports only the version of its package")]
fn binary_reports_its_package_version(
    world: &mut MachineWorld,
    binary_name: String,
    crate_name: String,
) {
    world
        .member(&crate_name)
        .binaries
        .insert(BinaryName::try_from(binary_name.as_str()).expect("a binary name"));
    world
        .machine
        .hold_cargo_binary(&binary_name, format!("{binary_name} 0.1.0\n"));
}

#[given(expr = "another {string} comes before cargo's on Alice's search path")]
fn another_binary_shadows(world: &mut MachineWorld, binary_name: String) {
    world
        .machine
        .hold_machine_search_path_entry_first(filesystem_root().join("tools"));
    world.machine.hold_binary(
        shadowing_copy_of(&binary_name),
        format!("{binary_name} 1.0.0\n"),
    );
}

fn shadowing_copy_of(binary_name: &str) -> PathBuf {
    filesystem_root().join("tools").join(
        BinaryName::try_from(binary_name)
            .expect("a binary name")
            .file_name(),
    )
}

fn left_behind_from(world: &mut MachineWorld, binary: &str, revision: &str) {
    world
        .machine
        .hold_cargo_binary(binary, format!("{binary} {revision}\n"));
}

#[given(expr = "an earlier build of the dotfiles workspace left the binary {string} behind")]
fn an_earlier_build_left_a_binary(world: &mut MachineWorld, binary: String) {
    world.machine.hold_commit_in_clone(
        dotfiles_repository_path(),
        Revision::from(EARLIER_WORKSPACE_REVISION),
    );
    left_behind_from(world, &binary, EARLIER_WORKSPACE_REVISION);
}

#[given(
    expr = "an earlier build of the dotfiles workspace left the binaries {string} and {string} \
            behind"
)]
fn an_earlier_build_left_two_binaries(world: &mut MachineWorld, first: String, second: String) {
    an_earlier_build_left_a_binary(world, first);
    an_earlier_build_left_a_binary(world, second);
}

#[given(
    expr = "a build from a commit no declared clone holds left the binary {string} where cargo \
            installs"
)]
fn a_build_no_clone_accounts_for_left_a_binary(world: &mut MachineWorld, binary: String) {
    left_behind_from(world, &binary, UNKNOWN_REVISION);
}

#[given(expr = "a binary {string} that names no commit sits where cargo installs")]
fn an_unstamped_binary_sits_where_cargo_installs(world: &mut MachineWorld, binary: String) {
    world
        .machine
        .hold_cargo_binary(&binary, format!("{binary} 0.1.0\n"));
}

#[given(expr = "the clone of the dotfiles repository cannot be opened to look up a commit")]
fn the_clone_cannot_be_opened(world: &mut MachineWorld) {
    world
        .machine
        .make_clone_unopenable(dotfiles_repository_path());
}

#[given(
    expr = "cargo installed {string} from crates.io, with a binary that reports a commit of the \
            dotfiles workspace"
)]
fn cargo_installed_a_registry_crate_reporting_a_commit(
    world: &mut MachineWorld,
    crate_name: String,
) {
    world.machine.install_registry_crate(
        &CrateName::from(crate_name.as_str()),
        &CrateVersion::try_from("1.0.0").expect("a version"),
    );
    an_earlier_build_left_a_binary(world, crate_name);
}

#[given(expr = "cargo records {string} as installed from the dotfiles repository")]
fn cargo_records_a_member(world: &mut MachineWorld, crate_name: String) {
    world.machine.hold_install_record(
        &CrateName::from(crate_name.as_str()),
        &dotfiles_repository(),
        &Revision::from(WORKSPACE_REVISION),
        &[BinaryName::try_from(crate_name.as_str()).expect("a binary name")],
    );
}

#[given(expr = "cargo records {string} as installed from Bob's tools repository")]
fn cargo_records_a_crate_from_bobs_tools(world: &mut MachineWorld, crate_name: String) {
    world.machine.hold_install_record(
        &CrateName::from(crate_name.as_str()),
        &named_repository("Bob/tools"),
        &Revision::from(EARLIER_WORKSPACE_REVISION),
        &[BinaryName::try_from(crate_name.as_str()).expect("a binary name")],
    );
}

#[given(expr = "cargo refuses to uninstall anything on Alice's machine")]
fn cargo_refuses_to_uninstall(world: &mut MachineWorld) {
    world.machine.refuse_every_uninstall();
}

#[then(expr = "cargo no longer records {string} on Alice's machine")]
fn cargo_no_longer_records(world: &mut MachineWorld, crate_name: String) {
    assert!(
        !world
            .machine
            .cargo_records_the_crate(&CrateName::from(crate_name.as_str())),
        "cargo still records {crate_name}"
    );
}

#[then(expr = "cargo still records {string} on Alice's machine")]
fn cargo_still_records(world: &mut MachineWorld, crate_name: String) {
    assert!(
        world
            .machine
            .cargo_records_the_crate(&CrateName::from(crate_name.as_str())),
        "cargo no longer records {crate_name}"
    );
}

#[then(expr = "the change set reports {int} binary/binaries to remove")]
fn change_set_reports_removals(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.change_set().withdrawals.len(), expected);
}

#[then(expr = "the binary {string} is gone from where cargo installs on Alice's machine")]
fn the_binary_is_gone(world: &mut MachineWorld, binary: String) {
    assert!(
        !world.machine.holds_cargo_binary(&binary),
        "{binary} is still there"
    );
}

#[then(expr = "the binary {string} is still where cargo installs on Alice's machine")]
fn the_binary_is_still_there(world: &mut MachineWorld, binary: String) {
    assert!(
        world.machine.holds_cargo_binary(&binary),
        "{binary} is gone"
    );
}

#[then(expr = "the binary {string} was never asked for its version")]
fn the_binary_was_never_asked_its_version(world: &mut MachineWorld, binary: String) {
    let path = world.machine.cargo_binaries_directory().join(
        BinaryName::try_from(binary.as_str())
            .expect("a binary name")
            .file_name(),
    );

    assert!(
        !world.machine.versions_asked().contains(&path),
        "{} was asked for its version",
        path.display()
    );
}

#[given(expr = "cargo's bin directory is not on Alice's search path")]
fn cargo_binaries_are_not_on_the_search_path(world: &mut MachineWorld) {
    world.machine.clear_the_search_path();
    world
        .machine
        .hold_user_search_path_entry(world.machine.binaries_directory());
}

#[then(expr = "the change set reports a finding for {string} that another {string} shadows it")]
fn change_set_reports_a_shadowing_finding(world: &mut MachineWorld, name: String, binary: String) {
    assert_eq!(
        world.finding_of(&name),
        &Finding::OnSearchPath(vec![SearchPathFinding::Shadowed {
            by: shadowing_copy_of(&binary),
            binary: BinaryName::try_from(binary.as_str()).expect("a binary name"),
        }])
    );
}

#[given(expr = "Alice's machine is executing the binary {string}")]
fn machine_is_executing(world: &mut MachineWorld, binary_name: String) {
    world.machine.execute_binary(&binary_name);
}

#[given(expr = "Alice's machine is executing the binary {string} and will not release it")]
fn machine_will_not_release(world: &mut MachineWorld, binary_name: String) {
    world
        .machine
        .execute_binary_that_cannot_be_displaced(&binary_name);
}

#[given(expr = "an earlier run superseded the binary {string} on Alice's machine")]
fn an_earlier_run_superseded(world: &mut MachineWorld, binary_name: String) {
    world.machine.leave_superseded_image(&binary_name);
}

#[given(expr = "an earlier run superseded the configurator's own binary on Alice's machine")]
fn an_earlier_run_superseded_the_configurator(world: &mut MachineWorld) {
    world.machine.leave_a_superseded_image_of_the_configurator();
}

#[then(expr = "{int} resource(s) is/are reported as held")]
fn resources_reported_as_held(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.outcome().held.len(), expected);
}

#[given(expr = "Alice's machine refuses links for want of a privilege")]
fn machine_refuses_links(world: &mut MachineWorld) {
    world.machine.refuse_links_for_want_of_a_privilege();
}

#[given(regex = r"^the installer for (.+) demands elevation on Alice's machine$")]
fn installer_demands_elevation(world: &mut MachineWorld, name: String) {
    world
        .machine
        .make_installer_demand_elevation(&ApplicationName::from(name.as_str()));
}

#[given(expr = "Alice allows elevation when asked")]
fn alice_allows_elevation(world: &mut MachineWorld) {
    world.machine.allow_elevation();
}

#[given(expr = "Alice declines elevation when asked")]
fn alice_declines_elevation(world: &mut MachineWorld) {
    world.machine.decline_elevation();
}

#[given(expr = "Alice's apply is already elevated")]
fn apply_is_already_elevated(world: &mut MachineWorld) {
    world.machine.start_the_apply_elevated();
}

#[then(expr = "Alice was asked for elevation {int} time(s)")]
fn alice_was_asked_for_elevation(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.machine.elevation_prompts(), expected);
}

#[then(expr = "Alice's run fails the link {string} with the privilege it was refused")]
fn the_run_fails_a_link_refused_a_privilege(world: &mut MachineWorld, name: String) {
    let refused: Vec<OsError> = world
        .outcome()
        .failed
        .iter()
        .filter(|failure| failure.resource.name() == name)
        .filter_map(|failure| match &failure.reason {
            FailureReason::Refused(PrivilegeRefusal {
                work: ElevatedWork::Link { .. },
                os_error,
            }) => Some(*os_error),
            FailureReason::Refused(_) | FailureReason::Error(_) => None,
        })
        .collect();

    assert_eq!(refused, vec![PRIVILEGE_NOT_HELD]);
}

#[then(expr = "Alice's run holds {string} because elevation was declined")]
fn the_run_holds_an_entry_for_declined_elevation(world: &mut MachineWorld, name: String) {
    let reasons: Vec<&HeldReason> = world
        .outcome()
        .held
        .iter()
        .filter(|held| held.resource.name() == name)
        .map(|held| &held.reason)
        .collect();

    assert_eq!(reasons, vec![&HeldReason::ElevationDeclined]);
}

#[then(expr = "{int} binary/binaries is/are superseded on Alice's machine")]
fn binaries_superseded(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.machine.superseded_image_count(), expected);
}

#[then(expr = "replacing the binary {string} was tried {int} time(s)")]
fn replacing_a_binary_was_tried(world: &mut MachineWorld, binary: String, expected: usize) {
    let replaced = CrateName::from(binary.as_str());
    let tries = world
        .machine
        .cargo_commands()
        .into_iter()
        .filter(|command| match command {
            CargoCommand::Placed(crate_name) | CargoCommand::Installed(crate_name) => {
                *crate_name == replaced
            }
            CargoCommand::ReapedBuildsExcept(_) | CargoCommand::Built { .. } => false,
        })
        .count();

    assert_eq!(tries, expected);
}

#[given(expr = "cargo installed {string} from content the workspace has since changed")]
fn installed_from_older_content(world: &mut MachineWorld, crate_name: String) {
    world.machine.hold_cargo_workspace_member_at(
        dotfiles_repository_path(),
        Revision::from(EARLIER_WORKSPACE_REVISION),
        CrateName::from(crate_name.as_str()),
        content_named("what it held before"),
    );
    built_from(world, &crate_name, EARLIER_WORKSPACE_REVISION);
}

#[given(expr = "cargo installed {string} from content the dotfiles repository cannot account for")]
fn installed_from_an_unreadable_revision(world: &mut MachineWorld, crate_name: String) {
    built_from(world, &crate_name, UNKNOWN_REVISION);
}

fn content_named(content: &str) -> Fingerprint {
    Fingerprint {
        crate_subtree: ObjectHash::from(content),
        workspace_bindings: BTreeMap::new(),
        lock_closure: ObjectHash::from("the lock closure"),
        dependency_subtrees: BTreeMap::new(),
    }
}

#[when(expr = "Alice plans")]
async fn alice_plans(world: &mut MachineWorld) {
    world.publish_workspace();
    world.fingerprint_before = Some(world.machine.fingerprint());

    let report = world.open_a_report(RunKind::Plan);
    world.change_set = Some(
        plan(&world.desired_state(), &world.machine, &report)
            .await
            .unwrap()
            .0,
    );
    world.report = Some(report);
}

#[when(expr = "Alice plans twice")]
async fn alice_plans_twice(world: &mut MachineWorld) {
    world.publish_workspace();
    world.fingerprint_before = Some(world.machine.fingerprint());

    let report = world.open_a_report(RunKind::Plan);
    world.change_set = Some(
        plan(&world.desired_state(), &world.machine, &report)
            .await
            .unwrap()
            .0,
    );
    world.second_change_set = Some(
        plan(&world.desired_state(), &world.machine, &report)
            .await
            .unwrap()
            .0,
    );
    world.report = Some(report);
}

async fn alice_applies_once(world: &mut MachineWorld) {
    let report = world.open_a_report(RunKind::Apply);
    let alone = ApplyLock::taken(world.log_directory.path()).unwrap();
    world.enactment = Some(
        apply(
            &alone,
            &world.desired_state(),
            &world.machine,
            &report,
            &world.answering,
            &SigningIn::none(),
            &world.self_replacement,
        )
        .await
        .unwrap(),
    );
    world.report = Some(report);
}

#[when(expr = "Alice applies")]
async fn alice_applies(world: &mut MachineWorld) {
    world.publish_workspace();
    world.fingerprint_before = Some(world.machine.fingerprint());

    alice_applies_once(world).await;
}

#[when(expr = "Alice applies twice")]
async fn alice_applies_twice(world: &mut MachineWorld) {
    world.publish_workspace();
    world.fingerprint_before = Some(world.machine.fingerprint());

    for _ in 0..2 {
        alice_applies_once(world).await;
    }
}

#[when(expr = "Alice withdraws the declaration of {string}")]
fn withdraw_declaration(world: &mut MachineWorld, name: String) {
    let withdrawn = ApplicationName::from(name.as_str());
    world.resources.retain(|resource| match resource {
        Resource::Application(Application::Installer(installer)) => installer.name != withdrawn,
        _ => true,
    });
}

#[when(expr = "Alice loads her configurations for a personal machine")]
async fn alice_loads_for_a_personal_machine(world: &mut MachineWorld) {
    alice_loads(world, MachineClass::Personal).await;
}

#[when(expr = "Alice applies her configurations for a personal machine")]
async fn alice_applies_her_configurations_for_a_personal_machine(world: &mut MachineWorld) {
    alice_loads(world, MachineClass::Personal).await;
    let desired_state = world.loaded.as_ref().unwrap_or_else(|| {
        panic!(
            "loading was refused: {}",
            world.loading_error.as_deref().unwrap_or_default()
        )
    });

    let report = world.open_a_report(RunKind::Apply);
    let alone = ApplyLock::taken(world.log_directory.path()).unwrap();
    let enactment = apply(
        &alone,
        desired_state,
        &world.machine,
        &report,
        &world.answering,
        &SigningIn::none(),
        &world.self_replacement,
    )
    .await
    .unwrap();
    world.enactment = Some(enactment);
    world.report = Some(report);
}

#[when(expr = "Alice applies, reading her configurations before anything else")]
async fn alice_applies_reading_her_configurations_first(world: &mut MachineWorld) {
    world.fingerprint_before = Some(world.machine.fingerprint());
    let applied = PlannedRun {
        labels: on_a_workstation(MachineClass::Personal),
        sources: write_the_configurations_alice_names(world),
    };
    let replaced = match &world.self_replacement {
        SelfReplacement::Available => None,
        SelfReplacement::Spent { replaced } => Some(replaced),
    };

    let report = world.open_a_report(RunKind::Apply);
    world.loaded_after_updating = Some(
        load_after_updating_if_it_must(
            replaced,
            &applied,
            &world.machine,
            &repositories_root(),
            &SourceReaders::local(),
            &report,
            &world.answering,
        )
        .await,
    );
    world.report = Some(report);
}

#[then(expr = "the run declined the newer build")]
fn the_run_declined_the_newer_build(world: &mut MachineWorld) {
    assert!(
        matches!(
            world.loaded_after_updating,
            Some(Ok(Loaded::DeclinedTheNewerBuild))
        ),
        "{:?}",
        world.loaded_after_updating
    );
}

#[then(expr = "the run obtained the newer build")]
fn the_run_obtained_the_newer_build(world: &mut MachineWorld) {
    assert!(
        matches!(
            world.loaded_after_updating,
            Some(Ok(Loaded::ObtainedANewerBuild))
        ),
        "{:?}",
        world.loaded_after_updating
    );
}

#[then(expr = "the run failed before reading her configurations")]
fn the_run_failed_before_reading(world: &mut MachineWorld) {
    assert!(
        matches!(world.loaded_after_updating, Some(Err(_))),
        "{:?}",
        world.loaded_after_updating
    );
}

#[when(expr = "Alice plans her configurations for a personal machine")]
async fn alice_plans_her_configurations_for_a_personal_machine(world: &mut MachineWorld) {
    alice_loads(world, MachineClass::Personal).await;
    let desired_state = world.loaded.as_ref().unwrap_or_else(|| {
        panic!(
            "loading was refused: {}",
            world.loading_error.as_deref().unwrap_or_default()
        )
    });

    let report = world.open_a_report(RunKind::Plan);
    world.change_set = Some(
        plan(desired_state, &world.machine, &report)
            .await
            .unwrap()
            .0,
    );
    world.report = Some(report);
}

fn write_the_configurations_alice_names(world: &mut MachineWorld) -> Vec<ConfigurationSource> {
    let documents = declaring_slots_where_none_do(&world.documents, &world.employers_documents);
    let directory = write_configurations(
        &documents,
        &world.stray_file_names,
        world.configurations_are_inside_a_checkout,
    );
    let checkout = directory
        .parent()
        .expect("configurations are written into a directory of a checkout")
        .to_path_buf();
    for held in &world.files_the_checkout_holds {
        world.machine.add_own_file(checkout.join(held));
    }
    for (folder, contents) in &world.estate_files {
        fs::create_dir_all(checkout.join(folder)).unwrap();
        fs::write(checkout.join(folder).join("estate.json"), contents).unwrap();
        world.machine.add_own_file(checkout.join(folder));
    }
    for folder in &world.estate_folders_holding_no_file {
        fs::create_dir_all(checkout.join(folder)).unwrap();
        world.machine.add_own_file(checkout.join(folder));
    }
    for (link_path, held) in &world.links_already_into_the_checkout {
        world
            .machine
            .create_link(
                &world.machine.resolve_against_home(link_path),
                &checkout.join(held),
            )
            .expect("the fake machine links wherever it is asked");
    }
    let first_source = match world.configurations_are_named {
        SourceNaming::InFull => named_in_full(directory),
        SourceNaming::RelativeToTheCheckout => named_relative_to(&checkout, &directory),
        SourceNaming::FromACheckoutBesideIt => named_from_a_checkout_beside(&checkout),
    };
    world.checkout = Some(checkout);

    let mut sources = vec![first_source];
    if !world.employers_documents.is_empty() {
        sources.push(named_in_full(write_configurations(
            &world.employers_documents,
            &[],
            true,
        )));
    }

    world.named_sources = sources.clone();
    sources
}

async fn alice_loads(world: &mut MachineWorld, machine: MachineClass) {
    let sources = write_the_configurations_alice_names(world);
    match load_desired_state(
        &sources,
        on_a_workstation(machine),
        &repositories_root(),
        &SourceReaders::local(),
    )
    .await
    {
        Ok(desired_state) => world.loaded = Some(desired_state),
        Err(error) => world.loading_error = Some(format!("{error:#}")),
    }
}

fn named_in_full(directory: PathBuf) -> ConfigurationSource {
    ConfigurationSource::LocalDirectory(
        AbsoluteDirectory::of(directory).expect("a temporary directory is absolute"),
    )
}

fn named_relative_to(working_directory: &Path, directory: &Path) -> ConfigurationSource {
    let relative = directory
        .strip_prefix(working_directory)
        .expect("the configurations are inside the working directory");
    ConfigurationSource::named(
        &format!("local:{}", relative.display()),
        &AbsoluteDirectory::of(working_directory.to_path_buf())
            .expect("a temporary directory is absolute"),
    )
    .expect("a relative local source names a directory under the working directory")
}

fn named_from_a_checkout_beside(checkout: &Path) -> ConfigurationSource {
    let beside = checkout.with_file_name(format!(
        "{}_beside",
        checkout
            .file_name()
            .expect("a checkout is a named directory")
            .to_string_lossy()
    ));
    fs::create_dir_all(beside.join(".git")).unwrap();
    let through_the_parent = Path::new("..")
        .join(
            checkout
                .file_name()
                .expect("a checkout is a named directory"),
        )
        .join("config");

    ConfigurationSource::named(
        &format!("local:{}", through_the_parent.display()),
        &AbsoluteDirectory::of(beside).expect("a temporary directory is absolute"),
    )
    .expect("a local source names a directory relative to the working directory")
}

const SLOTS_PER_BANK: &str = "slots_per_bank";

fn declares_slots(document: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(document)
        .is_ok_and(|parsed| parsed.get(SLOTS_PER_BANK).is_some())
}

fn selects_every_machine(document: &serde_json::Value) -> bool {
    match document.get("applies_to") {
        Some(serde_json::Value::Object(axes)) => axes.is_empty(),
        _ => false,
    }
}

fn parsed_if_json(document: &str) -> Option<serde_json::Value> {
    serde_json::from_str(document).ok()
}

fn declaring_slots_where_none_do(documents: &[String], others: &[String]) -> Vec<String> {
    if documents
        .iter()
        .chain(others)
        .any(|document| declares_slots(document))
    {
        return documents.to_vec();
    }
    let parsed: Vec<Option<serde_json::Value>> = documents
        .iter()
        .map(|document| parsed_if_json(document))
        .collect();
    let chosen = parsed
        .iter()
        .position(|document| document.as_ref().is_some_and(selects_every_machine))
        .or_else(|| {
            parsed
                .iter()
                .position(|document| document.as_ref().is_some_and(serde_json::Value::is_object))
        });
    documents
        .iter()
        .zip(parsed)
        .enumerate()
        .map(|(position, (written, parsed))| match (chosen, parsed) {
            (Some(chosen), Some(mut document)) if chosen == position => {
                document[SLOTS_PER_BANK] = serde_json::json!(2);
                document.to_string()
            }
            _ => written.clone(),
        })
        .collect()
}

fn write_configurations(
    documents: &[String],
    stray_file_names: &[String],
    inside_a_checkout: bool,
) -> PathBuf {
    static NEXT_CHECKOUT_NUMBER: AtomicUsize = AtomicUsize::new(0);

    let checkout = env::temp_dir().join(format!(
        "dotfiles_loading_scenarios/{}/{}",
        process::id(),
        NEXT_CHECKOUT_NUMBER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&checkout);
    let directory = checkout.join("config");
    fs::create_dir_all(&directory).unwrap();
    if inside_a_checkout {
        fs::create_dir_all(checkout.join(".git")).unwrap();
    }

    for (position, contents) in documents.iter().enumerate() {
        fs::write(
            directory.join(format!("{position:02}.dotconfig.json")),
            contents,
        )
        .unwrap();
    }
    for file_name in stray_file_names {
        fs::write(directory.join(file_name), "not a configuration").unwrap();
    }

    directory
}

#[given(expr = "{int} runs have already been logged")]
fn earlier_runs_have_been_logged(world: &mut MachineWorld, count: usize) {
    for _ in 0..count {
        drop(world.open_a_report(RunKind::Apply));
    }
}

#[then(expr = "the log of Alice's run names {string}")]
fn the_log_names(world: &mut MachineWorld, expected: String) {
    let path = world
        .report
        .as_ref()
        .expect("the scenario has not run yet")
        .log_path();
    let written = fs::read_to_string(&path).unwrap();

    assert!(
        written.contains(&expected),
        "expected the log to name {expected:?}, got:\n{written}"
    );
}

#[then(expr = "Alice's run reports {string} as {string} and then as {string}")]
fn the_run_reports_an_entry_starting_and_ending(
    world: &mut MachineWorld,
    name: String,
    starting: String,
    ending: String,
) {
    let shown = world.screen.text();
    let states: Vec<&str> = shown
        .lines()
        .filter_map(|line| line.split_once(&format!(" {name}: ")))
        .map(|(_, state)| state.split(' ').next().unwrap_or(state))
        .collect();

    assert_eq!(states, [starting, ending], "{shown}");
}

#[then(expr = "Alice's run closes on a tally of {int} converged, {int} failed and {int} held")]
fn the_run_closes_on_a_tally(
    world: &mut MachineWorld,
    converged: usize,
    failed: usize,
    held: usize,
) {
    let shown = world.screen.text();
    let last = shown.lines().last().unwrap_or_default();

    assert!(
        last.starts_with(&format!(
            "{converged} converged, {failed} failed, {held} held, "
        )),
        "{shown}"
    );
}

#[then(expr = "Alice's run closes on a tally counting {int} still blocked")]
fn the_run_closes_on_a_tally_counting_blocked(world: &mut MachineWorld, blocked: usize) {
    let shown = world.screen.text();
    let last = shown.lines().last().unwrap_or_default();

    assert!(
        last.contains(&format!(" {blocked} still blocked, ")),
        "{shown}"
    );
}

#[then(expr = "Alice's run shows the binary {string} as blocked by what blocks it")]
fn the_run_shows_a_binary_blocked(world: &mut MachineWorld, binary: String) {
    let shown_as = binary
        .strip_suffix(std::env::consts::EXE_SUFFIX)
        .unwrap_or(&binary);
    let because = world
        .outcome()
        .blocked
        .iter()
        .find(|blocked| blocked.resource.to_string().contains(shown_as))
        .map(|blocked| blocked.impediment.to_string())
        .unwrap_or_else(|| panic!("{shown_as} was not blocked"));
    let diagnostics = world.diagnostics_shown();
    let after_the_entry = diagnostics
        .split_once(&format!(" {shown_as}: blocked\n"))
        .map(|(_, after)| after.lines().next().unwrap_or_default().to_owned())
        .unwrap_or_default();

    assert!(
        after_the_entry.contains(&because),
        "{}",
        world.screen.text()
    );
}

#[then(expr = "{int} runs are logged")]
fn runs_are_logged(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.logged_runs(), expected);
}

#[then(expr = "the change set reports {int} change(s)")]
fn change_set_reports_changes(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.change_set().changes.len(), expected);
}

#[then(expr = "the change set reports {int} change(s) to the workspace's crates")]
fn change_set_reports_member_changes(world: &mut MachineWorld, expected: usize) {
    let member_changes = world
        .change_set()
        .changes
        .iter()
        .filter(|change| matches!(change.resource, ChangeSetResource::Member(_)))
        .count();
    assert_eq!(member_changes, expected);
}

#[then(expr = "the change set reports {int} blocked resource(s)")]
fn change_set_reports_blocked(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.change_set().blocked.len(), expected);
}

#[then(expr = "the change set names the cargo workspace in the dotfiles repository as uncloned")]
fn change_set_names_the_workspace_as_uncloned(world: &mut MachineWorld) {
    let uncloned: Vec<&CargoWorkspace> = world
        .change_set()
        .uncloned
        .iter()
        .map(|workspace| workspace.declared())
        .collect();

    assert_eq!(
        uncloned,
        [&CargoWorkspace {
            repository: dotfiles_repository(),
        }]
    );
}

#[then(expr = "the change set reports the clone of {string} as shallow")]
fn change_set_reports_a_shallow_clone(world: &mut MachineWorld, name: String) {
    let reason = world.drift_of(&name);

    assert!(
        matches!(reason, DriftReason::ShallowClone { .. }),
        "{reason:?}"
    );
}

fn assert_branch_drift(world: &MachineWorld, name: &str, expected: &BranchDrift) {
    let reason = world.drift_of(name);
    let DriftReason::Branch(drift) = reason else {
        panic!("{reason:?}");
    };

    assert_eq!(drift, expected);
}

#[then(expr = "the change set reports the clone of {string} as on {string} rather than {string}")]
fn change_set_reports_a_clone_on_another_branch(
    world: &mut MachineWorld,
    name: String,
    checked_out: String,
    declared: String,
) {
    assert_branch_drift(
        world,
        &name,
        &BranchDrift::NotCheckedOut {
            declared: GitReferenceName::from(declared),
            checked_out: CheckedOut::Branch(GitReferenceName::from(checked_out)),
        },
    );
}

#[then(expr = "the change set reports the clone of {string} as on no branch rather than {string}")]
fn change_set_reports_a_clone_on_no_branch(
    world: &mut MachineWorld,
    name: String,
    declared: String,
) {
    assert_branch_drift(
        world,
        &name,
        &BranchDrift::NotCheckedOut {
            declared: GitReferenceName::from(declared),
            checked_out: CheckedOut::NoBranch,
        },
    );
}

#[then(expr = "the change set reports the clone of {string} as behind the tip of {string}")]
fn change_set_reports_a_clone_behind_the_tip(
    world: &mut MachineWorld,
    name: String,
    branch: String,
) {
    assert_branch_drift(
        world,
        &name,
        &BranchDrift::WithoutTheTip {
            branch: GitReferenceName::from(branch),
            commit: commit_behind_the_tip(),
            tip: tip_on_origin(),
        },
    );
}

#[then(expr = "the change set reports the branches of the origin of {string} as unlisted")]
fn change_set_reports_an_origin_as_unlisted(world: &mut MachineWorld, name: String) {
    let impediment = world.impediment_of(&name);

    assert!(
        matches!(impediment, Impediment::ActualStateUnreadable(_))
            && impediment
                .to_string()
                .contains("could not list its branches"),
        "{impediment:?}"
    );
}

#[then(expr = "the change set reports {string} as at none of the paths {string} and {string}")]
fn change_set_reports_an_application_at_none_of_its_paths(
    world: &mut MachineWorld,
    name: String,
    first: String,
    second: String,
) {
    let expected = PresenceCheck::PathExists {
        paths: Candidates::try_from(vec![PathBuf::from(first), PathBuf::from(second)])
            .expect("a scenario names at least one candidate"),
    };

    let reason = world.drift_of(&name);
    let DriftReason::NotInstalled { presence_check } = reason else {
        panic!("{reason:?}");
    };
    assert_eq!(*presence_check, expected);
}

#[then(
    expr = "the change set reports {string} as not installed where the latest release is {string}"
)]
fn change_set_reports_a_released_binary_not_installed(
    world: &mut MachineWorld,
    name: String,
    released: String,
) {
    let DriftReason::ReleaseNotInstalled {
        released: latest, ..
    } = world.drift_of(&name)
    else {
        panic!("{:?}", world.drift_of(&name));
    };

    assert_eq!(latest, &Version::try_from(released.as_str()).unwrap());
}

#[then(expr = "the change set reports {string} at {string} behind the latest release at {string}")]
fn change_set_reports_a_released_binary_behind(
    world: &mut MachineWorld,
    name: String,
    installed: String,
    released: String,
) {
    let DriftReason::BehindRelease {
        installed: held,
        released: latest,
        ..
    } = world.drift_of(&name)
    else {
        panic!("{:?}", world.drift_of(&name));
    };

    assert_eq!(
        (held, latest),
        (
            &Version::try_from(installed.as_str()).unwrap(),
            &Version::try_from(released.as_str()).unwrap()
        )
    );
}

#[then(expr = "the change set reports {string} at {string} where winget offers {string}")]
fn change_set_reports_a_winget_offer(
    world: &mut MachineWorld,
    name: String,
    installed: String,
    offered: String,
) {
    let reason = world.drift_of(&name);
    let DriftReason::WingetOffersNewer {
        installed: held,
        offered: offer,
    } = reason
    else {
        panic!("{reason:?}");
    };
    assert_eq!(*held, installed);
    assert_eq!(*offer, WingetVersion::from(offered.as_str()));
}

#[then(expr = "the change set reports {string} at {string} where {string} is declared")]
fn change_set_reports_another_version_than_declared(
    world: &mut MachineWorld,
    name: String,
    installed: String,
    declared: String,
) {
    let reason = world.drift_of(&name);
    let matches_the_declaration = match reason {
        DriftReason::WingetAtAnotherVersion {
            installed: held,
            declared: wanted,
        } => *held == installed && *wanted == WingetVersion::from(declared.as_str()),
        DriftReason::UvAtAnotherVersion {
            installed: held,
            declared: wanted,
        } => {
            *held == UvToolVersion::from(installed.as_str())
                && *wanted == UvToolVersion::from(declared.as_str())
        }
        DriftReason::DotnetAtAnotherVersion {
            installed: held,
            declared: wanted,
        } => *held == dotnet_tool_version(&installed) && *wanted == dotnet_tool_version(&declared),
        DriftReason::CargoAtAnotherVersion {
            installed: held,
            wanted: WantedVersion::Declared(wanted),
        } => {
            *held == CrateVersion::try_from(installed.as_str()).expect("a version")
                && *wanted == CrateVersion::try_from(declared.as_str()).expect("a version")
        }
        _ => false,
    };

    assert!(matches_the_declaration, "{reason:?}");
}

#[then(
    expr = "the change set reports {string} at {string} where {string} is the newest that resolves"
)]
fn change_set_reports_a_uv_tool_behind(
    world: &mut MachineWorld,
    name: String,
    installed: String,
    newest: String,
) {
    let reason = world.drift_of(&name);
    let DriftReason::UvBehindNewest {
        installed: held,
        newest: resolving,
    } = reason
    else {
        panic!("{reason:?}");
    };
    assert_eq!(*held, UvToolVersion::from(installed.as_str()));
    assert_eq!(*resolving, UvToolVersion::from(newest.as_str()));
}

#[then(
    expr = "the change set reports {string} at {string} where NuGet publishes {string} at the newest"
)]
fn change_set_reports_a_dotnet_tool_behind(
    world: &mut MachineWorld,
    id: String,
    installed: String,
    newest: String,
) {
    let reason = world.drift_of(&id);
    let DriftReason::DotnetBehindNewest {
        installed: held,
        newest: published,
    } = reason
    else {
        panic!("{reason:?}");
    };
    assert_eq!(*held, dotnet_tool_version(&installed));
    assert_eq!(*published, dotnet_tool_version(&newest));
}

#[then(
    expr = "the change set reports {string} at {string} where crates.io publishes {string} at the newest"
)]
fn change_set_reports_a_crate_behind(
    world: &mut MachineWorld,
    name: String,
    installed: String,
    newest: String,
) {
    let reason = world.drift_of(&name);
    let DriftReason::CargoAtAnotherVersion {
        installed: held,
        wanted,
    } = reason
    else {
        panic!("{reason:?}");
    };
    assert_eq!(
        *held,
        CrateVersion::try_from(installed.as_str()).expect("a version")
    );
    assert_eq!(
        *wanted,
        WantedVersion::NewestPublished(CrateVersion::try_from(newest.as_str()).expect("a version"))
    );
}

fn binary_drift<'world>(
    world: &'world MachineWorld,
    name: &str,
    binary: &str,
) -> &'world BinaryDrift {
    let DriftReason::OwnCopies { installs, .. } = world.drift_of(name) else {
        panic!("{:?}", world.drift_of(name));
    };

    installs
        .iter()
        .find(|drift| drift.binary == BinaryName::try_from(binary).expect("a binary name"))
        .unwrap_or_else(|| panic!("{binary} is not among {installs:?}"))
}

#[then(expr = "the change set reports the binary {string} of {string} as absent")]
fn change_set_reports_a_binary_absent(world: &mut MachineWorld, binary: String, name: String) {
    let drift = binary_drift(world, &name, &binary);

    assert!(matches!(drift.copy, CopyDrift::Absent), "{drift:?}");
}

#[then(expr = "the change set reports the binary {string} of {string} as stale")]
fn change_set_reports_a_binary_stale(world: &mut MachineWorld, binary: String, name: String) {
    let drift = binary_drift(world, &name, &binary);

    assert!(matches!(drift.copy, CopyDrift::Stale(_)), "{drift:?}");
}

#[then(expr = "the change set reports the binary {string} of {string} as shadowed")]
fn change_set_reports_a_binary_shadowed(world: &mut MachineWorld, binary: String, name: String) {
    let drift = binary_drift(world, &name, &binary);

    assert_eq!(drift.shadowed_by, Some(shadowing_copy_of(&binary)));
}

#[then(expr = "the change set reports {string} as registered with the arguments {string}")]
fn change_set_reports_a_server_with_other_arguments(
    world: &mut MachineWorld,
    name: String,
    arguments: String,
) {
    let reason = world.drift_of(&name);
    let DriftReason::Server(difference) = reason else {
        panic!("{reason:?}");
    };
    assert_eq!(*difference, ServerDifference::OtherArguments(arguments));
}

#[then(
    expr = "the change set reports {string} as blocked because it printed {string} where its \
            version belongs"
)]
fn change_set_reports_a_version_not_reported(
    world: &mut MachineWorld,
    name: String,
    printed: String,
) {
    let impediment = world.impediment_of(&name);
    let Impediment::ActualStateUnreadable(UnreadableReason::VersionUnreported(
        UnreportedVersion::NotAVersion { printed: held, .. },
    )) = impediment
    else {
        panic!("{impediment:?}");
    };

    assert_eq!(held, &printed);
}

#[then(
    expr = "the change set reports {string} as blocked because {string} has published no release"
)]
fn change_set_reports_no_release(world: &mut MachineWorld, name: String, owner_and_name: String) {
    let impediment = world.impediment_of(&name);
    let Impediment::ActualStateUnreadable(UnreadableReason::NoRelease { repository }) = impediment
    else {
        panic!("{impediment:?}");
    };
    assert_eq!(*repository, named_repository(&owner_and_name));
}

#[then(
    expr = "the change set reports {string} as blocked because its actual state could not be read"
)]
fn change_set_reports_a_read_failure(world: &mut MachineWorld, name: String) {
    let impediment = world.impediment_of(&name);
    let Impediment::ActualStateUnreadable(UnreadableReason::ReadFailed(ReadFailure::Dart(
        DartReadFailure::OriginUnlisted { failure, .. },
    ))) = impediment
    else {
        panic!("{impediment:?}");
    };
    assert_eq!(failure.exited, ORIGIN_REFUSING_AUTHENTICATION);
    assert_eq!(failure.standard_error, AUTHENTICATION_FAILED);
}

#[then(
    expr = "the change set reports {string} as blocked for want of {word}'s bin directory on the \
            search path"
)]
fn change_set_reports_a_bin_directory_absent(world: &mut MachineWorld, name: String, tool: String) {
    let requirement = match tool.as_str() {
        "cargo" => Requirement::CargoBinariesOnSearchPath,
        "dart" => Requirement::DartBinariesOnSearchPath,
        other => panic!("no scenario puts {other}'s bin directory on the search path"),
    };

    let impediment = world.impediment_of(&name);
    let Impediment::Absent(absent) = impediment else {
        panic!("{impediment:?}");
    };
    assert_eq!(*absent, requirement);
}

#[then(expr = "the change set reports {string} as blocked because pwsh is not on the path")]
fn change_set_reports_pwsh_absent(world: &mut MachineWorld, name: String) {
    let impediment = world.impediment_of(&name);
    let Impediment::Absent(absent) = impediment else {
        panic!("{impediment:?}");
    };
    assert_eq!(*absent, Requirement::Tool(Tool::PowerShell));
}

#[then(expr = "the change set reports {string} as set to {string}")]
fn change_set_reports_a_variable_set_to(world: &mut MachineWorld, name: String, value: String) {
    let reason = world.drift_of(&name);
    let DriftReason::VariableSetTo(held) = reason else {
        panic!("{reason:?}");
    };
    assert_eq!(*held, VariableValue::from(value.as_str()));
}

#[then(expr = "the change set mentions {string}")]
fn change_set_mentions(world: &mut MachineWorld, text: String) {
    let rendered = world.change_set().to_string();
    assert!(
        rendered.contains(&text),
        "expected the change set to mention {text:?}, got:\n{rendered}"
    );
}

#[then(expr = "the change set does not mention {string}")]
fn change_set_does_not_mention(world: &mut MachineWorld, text: String) {
    let rendered = world.change_set().to_string();
    assert!(
        !rendered.contains(&text),
        "expected the change set not to mention {text:?}, got:\n{rendered}"
    );
}

#[then(expr = "the run reports a notice mentioning {string}")]
fn the_run_reports_a_notice_mentioning(world: &mut MachineWorld, text: String) {
    let notices: Vec<String> = world
        .outcome()
        .notices
        .iter()
        .map(ToString::to_string)
        .collect();

    assert!(
        notices.iter().any(|notice| notice.contains(&text)),
        "{notices:?}"
    );
}

#[then(expr = "the change set reports the machine as converged")]
fn change_set_reports_converged(world: &mut MachineWorld) {
    assert!(world.change_set().is_converged());
}

#[then(expr = "the change set does not report the machine as converged")]
fn change_set_reports_unconverged(world: &mut MachineWorld) {
    assert!(!world.change_set().is_converged());
}

#[then(expr = "the change set lists the application before the symlink")]
fn application_precedes_symlink(world: &mut MachineWorld) {
    let kinds: Vec<_> = world
        .change_set()
        .changes
        .iter()
        .map(|change| change.resource.kind())
        .collect();
    let application = kinds
        .iter()
        .position(|kind| *kind == dotfiles_configurator::configuration::ResourceKind::Application);
    let symlink = kinds
        .iter()
        .position(|kind| *kind == dotfiles_configurator::configuration::ResourceKind::Symlink);

    assert!(
        application < symlink,
        "expected the application ahead of the symlink, got {kinds:?}"
    );
}

#[then(expr = "both change sets are the same")]
fn both_change_sets_are_the_same(world: &mut MachineWorld) {
    assert_eq!(
        format!("{:?}", world.change_set),
        format!("{:?}", world.second_change_set)
    );
}

#[then(expr = "nothing on Alice's machine has changed")]
fn nothing_changed(world: &mut MachineWorld) {
    assert_eq!(
        world.fingerprint_before.as_deref(),
        Some(world.machine.fingerprint().as_str())
    );
}

#[then(expr = "the machine is reported as converged")]
fn machine_reported_converged(world: &mut MachineWorld) {
    assert!(world.outcome().is_converged(), "{:?}", world.outcome());
}

#[then(expr = "the machine is not reported as converged")]
fn machine_reported_unconverged(world: &mut MachineWorld) {
    assert!(!world.outcome().is_converged());
}

#[then(expr = "{int} resource(s) is/are reported as failed")]
fn resources_failed(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.outcome().failed.len(), expected);
}

#[then(expr = "{int} resource(s) is/are reported as blocked")]
fn resources_blocked(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.outcome().blocked.len(), expected);
}

#[then(expr = "the outcome names the cargo workspace in the dotfiles repository as uncloned")]
fn outcome_names_the_workspace_as_uncloned(world: &mut MachineWorld) {
    let uncloned: Vec<&CargoWorkspace> = world
        .outcome()
        .uncloned
        .iter()
        .map(|workspace| workspace.declared())
        .collect();

    assert_eq!(
        uncloned,
        [&CargoWorkspace {
            repository: dotfiles_repository(),
        }]
    );
}

#[then(expr = "the outcome names no workspace as uncloned")]
fn outcome_names_no_workspace_as_uncloned(world: &mut MachineWorld) {
    let uncloned = &world.outcome().uncloned;
    assert!(uncloned.is_empty(), "{uncloned:?}");
}

#[then(expr = "{int} resource(s) is/are reported as not having taken")]
fn resources_unverified(world: &mut MachineWorld, expected: usize) {
    assert_eq!(world.outcome().unverified.len(), expected);
}

#[then(expr = "Alice's own file at {string} is still there")]
fn own_file_is_still_there(world: &mut MachineWorld, path: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&path));
    assert!(
        world.machine.own_file_is_intact(&resolved),
        "{path} is no longer the file Alice put there"
    );
}

#[then(regex = r"^(.+) is installed on Alice's machine$")]
fn then_application_is_installed(world: &mut MachineWorld, name: String) {
    assert!(
        world
            .machine
            .application_is_installed(&ApplicationName::from(name.as_str()))
    );
}

#[then(regex = r"^(.+) is still installed on Alice's machine$")]
fn then_application_is_still_installed(world: &mut MachineWorld, name: String) {
    assert!(
        world
            .machine
            .application_is_installed(&ApplicationName::from(name.as_str()))
    );
}

#[then(regex = r"^installing (.+) was attempted (\d+) times?$")]
fn install_attempts(world: &mut MachineWorld, name: String, expected: usize) {
    assert_eq!(
        world
            .machine
            .install_attempts(&ApplicationName::from(name.as_str())),
        expected
    );
}

#[then(expr = "the command {string} was run {int} time(s)")]
fn declared_command_was_run(world: &mut MachineWorld, command: String, expected: usize) {
    assert_eq!(
        world.machine.times_the_declared_command_ran(&command),
        expected
    );
}

#[then(expr = "the dotfiles repository is cloned on Alice's machine")]
fn then_repository_is_cloned(world: &mut MachineWorld) {
    assert!(world.machine.dotfiles_repository_is_cloned());
}

#[then(expr = "the link {string} points into the dotfiles repository")]
fn link_points_into_repository(world: &mut MachineWorld, link_path: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&link_path));
    let target = world
        .machine
        .link_at(&resolved)
        .unwrap_or_else(|| panic!("nothing is linked at {}", resolved.display()));

    assert!(
        target.starts_with(dotfiles_repository_path()),
        "expected the link to point into the dotfiles repository, got {}",
        target.display()
    );
}

#[then(expr = "the link {string} resolves to {string} in Alice's checkout")]
fn link_resolves_into_the_checkout(world: &mut MachineWorld, link_path: String, held: String) {
    let checkout = world.checkout.as_ref().expect("nothing was loaded");
    let link = world.machine.resolve_against_home(Path::new(&link_path));
    let link_directory = link.parent().expect("a link sits in a directory");

    let resolved = world
        .machine
        .link_at(&link)
        .map(|target| link_directory.join(target));

    assert_eq!(resolved, Some(checkout.join(held)));
}

#[then(expr = "nothing is linked at {string}")]
fn nothing_is_linked_at(world: &mut MachineWorld, link_path: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&link_path));
    assert_eq!(world.machine.link_at(&resolved), None);
}

#[then(expr = "{string} still links to {string} in the dotfiles repository")]
fn still_links_into_the_repository(world: &mut MachineWorld, link_path: String, held: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&link_path));
    assert_eq!(
        world.machine.link_at(&resolved),
        Some(dotfiles_repository_path().join(held))
    );
}

#[then(expr = "{string} still links to {string} in Alice's home")]
fn still_links_into_the_home(world: &mut MachineWorld, link_path: String, held: String) {
    let resolved = world.machine.resolve_against_home(Path::new(&link_path));
    let target = world.machine.resolve_against_home(Path::new(&held));
    assert_eq!(world.machine.link_at(&resolved), Some(target));
}

#[then(expr = "the link {string} is planned as converged")]
fn link_is_planned_as_converged(world: &mut MachineWorld, link_path: String) {
    let change_set = world.change_set();
    let converged = change_set.converged.iter().any(|resource| {
        let ChangeSetResource::Declared(resource) = resource else {
            return false;
        };
        let Resource::Symlink(symlink) = resource.declared() else {
            return false;
        };
        symlink.link_path == Path::new(&link_path)
    });

    assert!(converged, "{change_set}");
}

#[then(expr = "loading is refused")]
fn loading_is_refused(world: &mut MachineWorld) {
    assert!(
        world.loading_error.is_some(),
        "loading succeeded when it should have been refused"
    );
}

#[then(expr = "no desired state is loaded")]
fn no_desired_state_is_loaded(world: &mut MachineWorld) {
    assert!(
        world.loaded.is_none(),
        "a desired state was loaded from configurations that could not all be read"
    );
}

#[then(expr = "the refusal mentions {string}")]
fn refusal_mentions(world: &mut MachineWorld, text: String) {
    let error = world
        .loading_error
        .as_ref()
        .expect("loading was not refused");
    assert!(
        error.contains(&text),
        "expected the refusal to mention {text:?}, got: {error}"
    );
}

#[then(expr = "the refusal mentions the generation the configuration needs")]
fn refusal_mentions_the_generation_needed(world: &mut MachineWorld) {
    refusal_mentions(
        world,
        format!("generation {}", BUILD_GENERATION.stepped_by(1)),
    );
}

#[then(expr = "the refusal mentions the generation this build is")]
fn refusal_mentions_the_generation_of_this_build(world: &mut MachineWorld) {
    refusal_mentions(world, format!("generation {BUILD_GENERATION}"));
}

#[then(expr = "{int} configuration(s) is/are waiting to be rewritten")]
fn configurations_waiting_to_be_rewritten(world: &mut MachineWorld, expected: usize) {
    let migrations = &world
        .loaded
        .as_ref()
        .expect("nothing was loaded")
        .migrations;

    assert_eq!(migrations.len(), expected, "{migrations:?}");
}

#[then(expr = "the desired state holds {int} symlink(s)")]
fn desired_state_holds_symlinks(world: &mut MachineWorld, expected: usize) {
    let symlinks = world
        .loaded
        .as_ref()
        .expect("nothing was loaded")
        .resources
        .iter()
        .filter(|resource| matches!(resource.declared(), Resource::Symlink(_)))
        .count();

    assert_eq!(symlinks, expected);
}

#[then(expr = "the desired state links {string}")]
fn desired_state_links(world: &mut MachineWorld, link_path: String) {
    let linked = world.linked_paths();
    assert!(
        linked.contains(&link_path),
        "expected {link_path:?} to be linked, got {linked:?}"
    );
}

#[then(expr = "the desired state does not link {string}")]
fn desired_state_does_not_link(world: &mut MachineWorld, link_path: String) {
    let linked = world.linked_paths();
    assert!(
        !linked.contains(&link_path),
        "expected {link_path:?} not to be linked, got {linked:?}"
    );
}

fn under_alices_home(world: &MachineWorld, path: &str) -> PathBuf {
    world.machine.home_directory().join(path)
}

fn clone_directory_of(owner_and_name: &str) -> PathBuf {
    let repository = named_repository(owner_and_name);
    let estate = match repository.owner.as_ref() {
        "Employer" | "Vendor" => "work",
        _ => "personal",
    };
    repositories_root_path()
        .join(estate)
        .join(repository.repository.as_ref())
}

fn inside_the_clone_of(owner_and_name: &str, path: &str) -> PathBuf {
    clone_directory_of(owner_and_name).join(path)
}

fn a_variable_named(name: &str) -> VariableName {
    VariableName::try_from(name).expect("a name a configuration may set")
}

#[given(expr = "Alice declares the environment variable {string} as {string}")]
fn declare_variable(world: &mut MachineWorld, name: String, value: String) {
    world.resources.push(Resource::EnvironmentVariable(
        EnvironmentVariable::Variable(Variable {
            name: a_variable_named(&name),
            value: VariableValue::from(value.as_str()),
        }),
    ));
}

#[given(expr = "Alice declares the search path entry {string} under her home directory")]
fn declare_search_path_entry_under_home(world: &mut MachineWorld, path: String) {
    world.resources.push(Resource::EnvironmentVariable(
        EnvironmentVariable::SearchPathEntry(SearchPathEntry {
            directory: SearchPathDirectory::Home {
                path: PathBuf::from(path),
            },
        }),
    ));
}

#[given(expr = "Alice declares the search path entry {string} in the repository {string}")]
fn declare_search_path_entry_in_repository(
    world: &mut MachineWorld,
    path: String,
    owner_and_name: String,
) {
    world.resources.push(Resource::EnvironmentVariable(
        EnvironmentVariable::SearchPathEntry(SearchPathEntry {
            directory: SearchPathDirectory::Repository {
                repository: named_repository(&owner_and_name),
                path: PathBuf::from(path),
            },
        }),
    ));
}

#[given(expr = "{string} is set to {string} on Alice's machine")]
fn machine_already_sets_variable(world: &mut MachineWorld, name: String, value: String) {
    world.machine.hold_environment_variable(
        &a_variable_named(&name),
        &VariableValue::from(value.as_str()),
    );
}

#[then(expr = "{string} is set to {string} on Alice's machine")]
fn machine_now_sets_variable(world: &mut MachineWorld, name: String, value: String) {
    assert_eq!(
        world.machine.environment_variable(&a_variable_named(&name)),
        Some(VariableValue::from(value.as_str()))
    );
}

#[given(expr = "{string} is already on Alice's own search path")]
fn directory_is_on_alices_search_path(world: &mut MachineWorld, path: String) {
    let directory = under_alices_home(world, &path);
    world.machine.hold_user_search_path_entry(directory);
}

#[given(expr = "{string} is already on the machine-wide search path")]
fn directory_is_on_the_machine_search_path(world: &mut MachineWorld, path: String) {
    let directory = under_alices_home(world, &path);
    world.machine.hold_machine_search_path_entry(directory);
}

#[given(expr = "nothing is on Alice's search path")]
fn nothing_is_on_the_search_path(world: &mut MachineWorld) {
    world.machine.clear_the_search_path();
}

#[given(expr = "Alice's machine holds no manifest")]
fn the_machine_holds_no_manifest(world: &mut MachineWorld) {
    world.machine.forget_the_machine_manifest();
}

#[given(expr = "Alice's last apply was for a {word} machine reading {string}")]
fn the_last_apply_was_recorded(world: &mut MachineWorld, class: String, source: String) {
    let class = MachineClass::from_str(&class).expect("a machine class");
    let mut manifest = manifest_for(class);
    manifest.recorded_run.configuration_sources = vec![RecordedSource::from(source)];
    world
        .machine
        .write_text_file(
            &MachineManifest::path_within(world.machine.home_directory()),
            rendered(manifest).document(),
        )
        .expect("a manifest on the fake machine");
}

#[given(expr = "Alice's machine holds a manifest written before runs were recorded")]
fn the_machine_holds_a_manifest_recording_no_run(world: &mut MachineWorld) {
    let document = serde_json::json!({
        "machine": {
            "repositories_directory_path": repositories_root_path().join("Personal"),
            "estates": {}
        }
    })
    .to_string();

    world
        .machine
        .write_text_file(
            &MachineManifest::path_within(world.machine.home_directory()),
            &document,
        )
        .expect("a manifest on the fake machine");
}

fn on_a_workstation(class: MachineClass) -> Labels {
    Labels {
        class,
        host: Host::Workstation,
    }
}

impl MachineWorld {
    fn resolve_the_run(
        &mut self,
        run: ResolvingRun,
        named_labels: Option<Labels>,
        named_sources: Vec<ConfigurationSource>,
    ) {
        match PlannedRun::resolved(run, named_labels, named_sources, &self.machine) {
            Ok(planned) => self.planned_run = Some(planned),
            Err(refusal) => self.loading_error = Some(refusal.to_string()),
        }
    }
}

#[when(expr = "Alice plans naming neither a machine nor a source")]
fn alice_plans_naming_nothing(world: &mut MachineWorld) {
    world.resolve_the_run(ResolvingRun::Plan, None, Vec::new());
}

#[when(expr = "Alice applies naming neither a machine nor a source")]
fn alice_applies_naming_nothing(world: &mut MachineWorld) {
    world.resolve_the_run(ResolvingRun::Apply, None, Vec::new());
}

#[when(expr = "Alice plans a personal machine naming no source")]
fn alice_plans_a_personal_machine_naming_no_source(world: &mut MachineWorld) {
    world.resolve_the_run(
        ResolvingRun::Plan,
        Some(on_a_workstation(MachineClass::Personal)),
        Vec::new(),
    );
}

#[when(expr = "Alice plans naming only the source {string}")]
fn alice_plans_naming_only_a_source(world: &mut MachineWorld, source: String) {
    let named = ConfigurationSource::of_recorded(&RecordedSource::from(source))
        .expect("a source written in full");
    world.resolve_the_run(ResolvingRun::Plan, None, vec![named]);
}

#[then(expr = "planning/applying is refused")]
fn planning_is_refused(world: &mut MachineWorld) {
    assert_eq!(world.planned_run, None);
    assert!(
        world.loading_error.is_some(),
        "the run was not refused, and none was resolved either"
    );
}

#[then(expr = "the plan/apply is for a {word} machine reading {string}")]
fn the_plan_is_for(world: &mut MachineWorld, class: String, source: String) {
    let expected = PlannedRun {
        labels: on_a_workstation(MachineClass::from_str(&class).expect("a machine class")),
        sources: vec![
            ConfigurationSource::of_recorded(&RecordedSource::from(source))
                .expect("a source written in full"),
        ],
    };

    assert_eq!(
        world.planned_run,
        Some(expected),
        "refused: {:?}",
        world.loading_error
    );
}

#[then(expr = "Alice's machine holds a manifest naming the repositories directory {string}")]
fn the_manifest_names_the_repositories_directory(world: &mut MachineWorld, leaf: String) {
    let held = world
        .machine
        .machine_manifest()
        .expect("the machine holds a manifest");
    let read: serde_json::Value = serde_json::from_str(&held).expect("a manifest that parses");

    assert_eq!(
        read["machine"]["repositories_directory_path"],
        serde_json::json!(repositories_root_path().join(leaf))
    );
}

#[then(expr = "the directory this program installs binaries into is on Alice's own search path")]
fn the_binaries_directory_is_on_alices_search_path(world: &mut MachineWorld) {
    let directory = world.machine.binaries_directory();
    let search_path = world.machine.user_search_path();

    assert!(search_path.contains(&directory), "{search_path:?}");
}

#[then(expr = "{string} is on Alice's own search path")]
fn directory_is_now_on_alices_search_path(world: &mut MachineWorld, path: String) {
    let directory = under_alices_home(world, &path);
    let search_path = world.machine.user_search_path();

    assert!(search_path.contains(&directory), "{search_path:?}");
}

#[then(expr = "{string} is on Alice's own search path exactly once")]
fn directory_is_on_alices_search_path_once(world: &mut MachineWorld, path: String) {
    let directory = under_alices_home(world, &path);
    let search_path = world.machine.user_search_path();
    let named = search_path
        .iter()
        .filter(|entry| *entry == &directory)
        .count();

    assert_eq!(named, 1, "{search_path:?}");
}

#[then(expr = "{string} is not on Alice's own search path")]
fn directory_is_not_on_alices_search_path(world: &mut MachineWorld, path: String) {
    let directory = under_alices_home(world, &path);
    let search_path = world.machine.user_search_path();

    assert!(!search_path.contains(&directory), "{search_path:?}");
}

#[then(expr = "{string} inside the clone of {string} is on Alice's own search path")]
fn directory_inside_a_clone_is_on_alices_search_path(
    world: &mut MachineWorld,
    path: String,
    owner_and_name: String,
) {
    let directory = inside_the_clone_of(&owner_and_name, &path);
    let search_path = world.machine.user_search_path();

    assert!(search_path.contains(&directory), "{search_path:?}");
}

#[given(expr = "Alice declines the change set")]
fn alice_declines(world: &mut MachineWorld) {
    world.answering = Answering::declining();
}

#[given(expr = "Alice has answered in advance")]
fn alice_answered_in_advance(world: &mut MachineWorld) {
    world.answering = Answering::of(Answer::InAdvance(
        Operator::of_this_run(true).expect("a run answered in advance is never refused"),
    ));
}

fn a_configuration_a_generation_behind() -> Migration {
    let configuration = Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::default(),
        github_account: GitHubAccount::from("Alice"),
        estate: None,
        slots_per_bank: None,
        workspaces: Vec::new(),
        resources: Vec::new(),
        notices: Vec::new(),
    };

    Migration::of(
        &migrated_configuration_path(),
        &configuration,
        BUILD_GENERATION.stepped_by(-1),
    )
    .expect("a configuration that can be written back")
}

fn migrated_configuration_path() -> PathBuf {
    dotfiles_repository_path()
        .join("config")
        .join("everywhere.dotconfig.json")
}

#[given(expr = "Alice's configuration is waiting to be rewritten a generation forward")]
fn a_configuration_is_waiting_to_be_rewritten(world: &mut MachineWorld) {
    world.migrations.push(a_configuration_a_generation_behind());
}

#[given(expr = "Alice's configuration is a generation back in a source that cannot be written")]
fn a_configuration_a_generation_back_cannot_be_rewritten(world: &mut MachineWorld) {
    world.announcements.push(Notice::SourceCannotBeRewritten {
        source: ConfigurationName::from("Alice/dotfiles/config/everywhere.dotconfig.json"),
        from: BUILD_GENERATION.stepped_by(-1),
    });
}

#[then(expr = "Alice's configuration was rewritten")]
fn the_configuration_was_rewritten(world: &mut MachineWorld) {
    assert!(world.machine.path_exists(&migrated_configuration_path()));
}

#[then(expr = "Alice's configuration was not rewritten")]
fn the_configuration_was_not_rewritten(world: &mut MachineWorld) {
    assert!(!world.machine.path_exists(&migrated_configuration_path()));
}

#[then(expr = "the run is reported as having done nothing")]
fn the_run_did_nothing(world: &mut MachineWorld) {
    assert!(world.was_declined());
}

#[then(expr = "the run asked once")]
fn the_run_asked_once(world: &mut MachineWorld) {
    assert_eq!(world.answering.questions_put.get(), 1);
}

#[then(expr = "the run asked nothing")]
fn the_run_asked_nothing(world: &mut MachineWorld) {
    assert_eq!(world.answering.questions_put.get(), 0);
}

#[then(expr = "Alice was shown {string} before it was converged")]
fn alice_was_shown_before_converging(world: &mut MachineWorld, resource: String) {
    let path = world
        .report
        .as_ref()
        .expect("the scenario has not run yet")
        .log_path();
    let written = fs::read_to_string(&path).unwrap();

    let shown = written
        .find(&format!("change  {resource}"))
        .unwrap_or_else(|| {
            panic!("the change set naming {resource:?} was never shown:\n{written}")
        });
    let converged = written
        .find(&format!("converged {resource}"))
        .unwrap_or_else(|| panic!("{resource:?} was never converged:\n{written}"));

    assert!(shown < converged, "{written}");
}

// 2026-10-24: Windows gives the main thread a 1 MiB stack, and a debug build's scenarios ran within
// 16 KiB of it.
const SCENARIO_RUNNER_STACK_BYTES: usize = 8 * 1024 * 1024;

fn main() {
    let runner = std::thread::Builder::new()
        .stack_size(SCENARIO_RUNNER_STACK_BYTES)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("the scenario runtime starts")
                .block_on(
                    MachineWorld::cucumber()
                        .fail_on_skipped()
                        .run_and_exit("tests/features"),
                );
        })
        .expect("the scenario runner thread starts");

    runner.join().expect("the scenario runner does not panic");
}

fn selector_written(applies_to: &str) -> String {
    match applies_to {
        "everywhere" => "{}".to_owned(),
        class => format!(r#"{{ "class": "{class}" }}"#),
    }
}
