// Each integration test file is its own crate and pulls this module in whole, so a helper only
// one of them needs reads as dead in the others.
#![allow(dead_code)]

use {
    crate::fake_machine::{
        FakeMachine, dotfiles_repository_path, home_directory_path, repositories_root,
    },
    cargo_workspace::Fingerprint,
    configuration::{
        Application, ApplicationName, ApplicationSource, ArchiveEntry, AssetPattern,
        BUILD_GENERATION, BinaryName, CargoPackage, CargoSource, CargoWorkspace, Configuration,
        ConfigurationName, DeclaredNotice, EstateDeclaration, EstateName, GitHubRepository, Host,
        Installer, Labels, LinkSource, MachineClass, MachineManifest, Migration, Package,
        PackageCurrency, PackageName, PresenceCheck, RecordedSource, ReleasedBinary,
        RenderedManifest, RepositoryName, Resource, Selector, SlotsPerBank, Symlink, Version,
        VersionWord, WingetPackage, WithinTheRepository,
    },
    dotfiles_configurator::{
        apply_lock::ApplyLock,
        configuration_source::AbsoluteDirectory,
        confirmation::Operator,
        convergence::{self, ApplyOutcome, ChangeSet, Enactment, SourceReadings, apply::apply},
        currency::SelfReplacement,
        desired_state::{DesiredState, EstateRoots, ResolvedConfiguration, SourceLocation},
        machine::{
            ReadMachine,
            local::git::{Credential, GitConfiguration},
            release_reading::{ReleaseAsset, ReleaseReading},
            workspace_reading::{MemberReading, WorkspaceReading},
        },
        prerequisite::{SignInCheck, SigningIn},
        reporting::{RunKind, RunReport, Screen},
    },
    estates::{Estates, ReadAnswer},
    git_names::Commit,
    std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        hash::{DefaultHasher, Hash, Hasher},
        io::{self, Write},
        num::NonZeroUsize,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    },
    tempfile::TempDir,
    url::Url,
};

#[derive(Debug, Clone, Default)]
pub struct CapturedScreen(Arc<Mutex<Vec<u8>>>);

impl Write for CapturedScreen {
    fn write(&mut self, written: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .expect("a screen nothing panicked while writing to")
            .extend_from_slice(written);
        Ok(written.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl CapturedScreen {
    pub fn text(&self) -> String {
        String::from_utf8(
            self.0
                .lock()
                .expect("a screen nothing panicked while writing to")
                .clone(),
        )
        .expect("a run writes text to its screen")
    }

    pub fn showing(&self) -> Screen {
        Screen::Lines(Box::new(self.clone()))
    }
}

pub struct Reporting {
    alone: ApplyLock,
    _logs: TempDir,
    report: RunReport,
    screen: CapturedScreen,
}

impl Reporting {
    pub fn opening(kind: RunKind) -> Self {
        let logs = tempfile::tempdir().expect("a directory to write run logs into");
        let screen = CapturedScreen::default();
        let report =
            RunReport::open_showing(logs.path(), kind, screen.showing()).expect("a run log");
        Self {
            alone: ApplyLock::taken(logs.path()).expect("an apply lock nothing else takes"),
            _logs: logs,
            report,
            screen,
        }
    }

    pub fn alone(&self) -> &ApplyLock {
        &self.alone
    }

    pub fn report(&self) -> &RunReport {
        &self.report
    }

    pub fn shown(&self) -> String {
        self.screen.text()
    }

    pub fn logged(&self) -> String {
        fs::read_to_string(self.report.log_path()).expect("a run writes its log")
    }
}

pub async fn plan(
    desired_state: &DesiredState,
    machine: &FakeMachine,
    report: &RunReport,
) -> anyhow::Result<(ChangeSet, SourceReadings)> {
    let standings = SignInCheck::made_on(machine).standings();
    convergence::plan(desired_state, machine, report, &standings).await
}

pub async fn planned(desired_state: &DesiredState, machine: &FakeMachine) -> ChangeSet {
    let (change_set, _) = plan(
        desired_state,
        machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect("a plan");
    change_set
}

pub async fn enacted(
    desired_state: &DesiredState,
    machine: &FakeMachine,
    reporting: &Reporting,
) -> ApplyOutcome {
    enacted_signing_in(desired_state, machine, reporting, &SigningIn::none()).await
}

pub async fn enacted_signing_in(
    desired_state: &DesiredState,
    machine: &FakeMachine,
    reporting: &Reporting,
    sign_ins: &SigningIn,
) -> ApplyOutcome {
    let enactment = apply(
        reporting.alone(),
        desired_state,
        machine,
        reporting.report(),
        &Operator::AnsweredInAdvance,
        sign_ins,
        &SelfReplacement::Available,
    )
    .await
    .unwrap();

    match enactment {
        Enactment::Enacted(outcome) => *outcome,
        Enactment::Declined(_) | Enactment::ReplacedItself { .. } => {
            panic!("the apply did not enact its change set")
        }
    }
}

pub fn estate_roots() -> Arc<EstateRoots> {
    let account = |login: &str| estates::Account::try_from(login).expect("an account login");
    let owner = |login: &str| github_owner::Owner::try_from(login).expect("an owner login");
    let estate = |name: &str| configuration::EstateName::try_from(name).expect("an estate name");
    EstateRoots::of(
        Estates::beneath(repositories_root())
            .with(
                estate("personal"),
                ["Alice", "AliceTools", "flutter"].map(owner),
                account("Alice"),
            )
            .and_then(|estates| {
                estates.with(
                    estate("work"),
                    ["Employer", "Vendor"].map(owner),
                    account("Employer"),
                )
            })
            .expect("two estates of distinct owners"),
    )
    .expect("an absolute repositories root")
}

pub const RECORDED_SOURCE: &str = "github:Alice/dotfiles/config";

pub fn manifest_for(machine: MachineClass) -> MachineManifest {
    MachineManifest {
        labels: Labels {
            class: machine,
            host: Host::Workstation,
        },
        configuration_sources: vec![RecordedSource::from(RECORDED_SOURCE.to_owned())],
        repositories_root: repositories_root(),
        estates: Vec::new(),
        slots_per_bank: SlotsPerBank::Two,
    }
}

pub fn rendered(manifest: MachineManifest) -> RenderedManifest {
    RenderedManifest::try_from(manifest)
        .expect("a manifest naming a directory spelled in UTF-8 renders")
}

pub fn no_credential() -> Credential {
    Credential::of(&ReadAnswer::Anonymous, |_| {
        panic!("no token is read for an anonymous answer")
    })
    .expect("nothing to read")
}

pub fn no_git_configuration() -> GitConfiguration {
    let nowhere = Path::new("no-such-home");
    GitConfiguration::kept_in(nowhere, nowhere.join(".gitconfig"))
}

#[track_caller]
pub fn assert_says_each_cause_once(failure: &(dyn std::error::Error + 'static)) {
    let causes: Vec<String> = anyhow::Chain::new(failure)
        .map(ToString::to_string)
        .collect();
    for (position, cause) in causes.iter().enumerate() {
        let repeated = causes
            .iter()
            .skip(position + 1)
            .find(|later| cause.contains(*later));
        assert!(repeated.is_none(), "{repeated:?} is said twice: {causes:?}");
    }
}

pub fn named_repository(owner_and_name: &str) -> GitHubRepository {
    let (owner, repository) = owner_and_name
        .split_once('/')
        .expect("a repository is written owner/name");
    GitHubRepository {
        owner: github_owner::Owner::try_from(owner).expect("an owner login"),
        repository: RepositoryName::from(repository),
    }
}

pub fn dotfiles_repository() -> GitHubRepository {
    named_repository("Alice/dotfiles")
}

fn dotfiles_checkout() -> AbsoluteDirectory {
    AbsoluteDirectory::of(dotfiles_repository_path())
        .expect("the fake machine roots its repositories")
}

pub fn reporting_its_version_in_the_second_word(
    entry: &str,
    owner_and_name: &str,
) -> ReleasedBinary {
    ReleasedBinary {
        repository: named_repository(owner_and_name),
        asset: AssetPattern::EndsWith(".zip".to_owned()),
        entry: ArchiveEntry::try_from(entry.to_owned()).expect("an entry naming a file"),
        version_arguments: vec!["--version".to_owned()],
        version_word: VersionWord::from(NonZeroUsize::new(2).expect("a word position")),
    }
}

pub const A_NEWER_CONFIGURATOR: &str = "10.0.0";

pub fn migrated_configuration_path() -> PathBuf {
    dotfiles_repository_path()
        .join("config")
        .join("everywhere.dotconfig.json")
}

pub fn a_configuration_a_generation_behind() -> Migration {
    let configuration = Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::default(),
        estate: None,
        slots_per_bank: None,
        workspaces: Vec::new(),
        resources: Vec::new(),
        notices: Vec::new(),
    };

    Migration::of(
        &migrated_configuration_path(),
        String::new(),
        &configuration,
        BUILD_GENERATION.stepped_by(-1),
    )
    .expect("a configuration that can be written back")
}

pub fn write_configurations(
    beneath: &Path,
    documents: &[String],
    stray_file_names: &[String],
    inside_a_checkout: bool,
) -> PathBuf {
    let checkout = tempfile::tempdir_in(beneath)
        .expect("a directory to write a checkout into")
        .keep();
    let directory = checkout.join("config");
    fs::create_dir_all(&directory).expect("a directory for the configurations");
    if inside_a_checkout {
        fs::create_dir_all(checkout.join(".git")).expect("a checkout");
    }

    for (position, contents) in documents.iter().enumerate() {
        fs::write(
            directory.join(format!("{position:02}.dotconfig.json")),
            contents,
        )
        .expect("a configuration written");
    }
    for file_name in stray_file_names {
        fs::write(directory.join(file_name), "not a configuration").expect("a file written");
    }

    directory
}

pub fn released_binary(entry: &str, owner_and_name: &str) -> Resource {
    Resource::Application(Application::ReleasedBinary(
        reporting_its_version_in_the_second_word(entry, owner_and_name),
    ))
}

pub fn publish_release(machine: &FakeMachine, owner_and_name: &str, tag: &str) {
    let repository = named_repository(owner_and_name);
    let asset = format!("{}-windows-x86_64.zip", repository.repository);
    machine.publish_release(
        repository,
        ReleaseReading {
            version: Version::try_from(tag).expect("a version"),
            assets: vec![ReleaseAsset {
                name: asset,
                download_url: Url::parse("https://example.invalid/release.zip")
                    .expect("an address"),
            }],
        },
    );
}

pub fn application_found_by_its_name_on_the_path(name: &str) -> Application {
    application_checked_by(
        name,
        PresenceCheck::CommandOnPath {
            command: name.to_owned(),
        },
    )
}

pub fn application_checked_by(name: &str, presence_check: PresenceCheck) -> Application {
    Application::Installer(Installer {
        name: ApplicationName::from(name),
        source: ApplicationSource::Uri {
            uri: Url::parse("https://example.invalid/installer.exe").expect("an address"),
            installer_file_name: format!("{name}.exe"),
        },
        presence_check,
    })
}

pub fn declared_application(name: &str) -> Resource {
    Resource::Application(application_found_by_its_name_on_the_path(name))
}

pub fn symlink_from_the_dotfiles_repository(source_path: &str, link_path: &str) -> Resource {
    Resource::Symlink(Symlink {
        source: LinkSource::DotfilesRepository(PathBuf::from(source_path)),
        link_path: PathBuf::from(link_path),
    })
}

pub fn linked_under_home(machine: &FakeMachine, link_path: &str) -> Option<PathBuf> {
    machine.link_at(&machine.resolve_against_home(Path::new(link_path)))
}

pub fn cargo_package(crate_name: &str) -> Resource {
    Resource::Package(Package::Cargo(CargoPackage {
        crate_name: crate_name.try_into().expect("a package name"),
        source: CargoSource::Registry {
            version: PackageCurrency::Latest,
        },
    }))
}

pub fn winget_package(id: &str) -> Resource {
    Resource::Package(Package::Winget(WingetPackage {
        id: id.into(),
        version: PackageCurrency::Latest,
    }))
}

pub fn content_held_now() -> Fingerprint {
    content_named("what the workspace holds now")
}

pub fn content_named(content: &str) -> Fingerprint {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    Fingerprint {
        crate_subtree: format!("{:040x}", hasher.finish())
            .parse()
            .expect("a tree id"),
        workspace_bindings: BTreeMap::new(),
        lock_closure: std::iter::empty().collect(),
        pinned_packages: Vec::new(),
        dependency_subtrees: BTreeMap::new(),
    }
}

pub const LAST_KNOWN: &str = "2222222222222222222222222222222222222222";
pub const ON_THE_REMOTE: &str = "3333333333333333333333333333333333333333";

pub fn commit(named: &str) -> Commit {
    Commit::try_from(named).expect("a full commit")
}

pub fn package(name: &str) -> PackageName {
    PackageName::try_from(name).expect("a package name")
}

pub fn workspace_at(revision: &str, members: &[(&str, &str)]) -> WorkspaceReading {
    WorkspaceReading {
        revision: commit(revision),
        members: members
            .iter()
            .map(|(name, content)| {
                (
                    package(name),
                    MemberReading {
                        directory: Path::new("tools").join(name),
                        desired: content_named(content),
                        binaries: BTreeSet::from([
                            BinaryName::try_from(*name).expect("a binary name")
                        ]),
                    },
                )
            })
            .collect(),
    }
}

pub fn read_out_of_a_checkout(
    resources: Vec<Resource>,
    workspaces: Vec<CargoWorkspace>,
    notices: Vec<DeclaredNotice>,
) -> DesiredState {
    read_from(
        SourceLocation::Checkout(dotfiles_checkout()),
        resources,
        workspaces,
        notices,
    )
}

pub fn read_out_of_the_dotfiles_repository(
    resources: Vec<Resource>,
    workspaces: Vec<CargoWorkspace>,
    notices: Vec<DeclaredNotice>,
) -> DesiredState {
    read_from(
        SourceLocation::Repository(dotfiles_repository()),
        resources,
        workspaces,
        notices,
    )
}

pub fn declaring(resources: Vec<Resource>, workspaces: Vec<CargoWorkspace>) -> DesiredState {
    read_out_of_a_checkout(resources, workspaces, Vec::new())
}

fn employers_repository() -> GitHubRepository {
    named_repository("Employer/dotfiles")
}

pub fn read_from_alice_and_her_employer(
    alices_resources: Vec<Resource>,
    employers_resources: Vec<Resource>,
) -> DesiredState {
    read_with_the_work_estate(alices_resources, employers_resources, None)
}

pub fn read_from_alice_and_the_configuration_of_the_work_estate(
    alices_resources: Vec<Resource>,
    employers_resources: Vec<Resource>,
) -> DesiredState {
    read_with_the_work_estate(
        alices_resources,
        employers_resources,
        Some(EstateDeclaration {
            name: EstateName::try_from("work").expect("an estate name"),
            folder: WithinTheRepository::try_from(Path::new("estates").join("work"))
                .expect("a folder within the repository"),
        }),
    )
}

fn read_with_the_work_estate(
    alices_resources: Vec<Resource>,
    employers_resources: Vec<Resource>,
    declared: Option<EstateDeclaration>,
) -> DesiredState {
    let everywhere = Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::default(),
        estate: None,
        slots_per_bank: None,
        workspaces: Vec::new(),
        resources: alices_resources,
        notices: Vec::new(),
    };
    let work = Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::of_class(MachineClass::Work),
        estate: declared,
        slots_per_bank: None,
        workspaces: Vec::new(),
        resources: employers_resources,
        notices: Vec::new(),
    };

    DesiredState::of(
        vec![
            ResolvedConfiguration::read(
                ConfigurationName::from("everywhere.dotconfig.json"),
                everywhere,
                SourceLocation::Checkout(dotfiles_checkout()),
                &estate_roots(),
            )
            .unwrap_or_else(|refusal| panic!("{refusal}")),
            ResolvedConfiguration::read(
                ConfigurationName::from("work.dotconfig.json"),
                work,
                SourceLocation::Repository(employers_repository()),
                &estate_roots(),
            )
            .unwrap_or_else(|refusal| panic!("{refusal}")),
        ],
        rendered(manifest_for(MachineClass::Work)),
        &home_directory_path(),
    )
    .expect("a set holding one configuration for every machine and one for this class")
}

fn read_from(
    location: SourceLocation,
    resources: Vec<Resource>,
    workspaces: Vec<CargoWorkspace>,
    notices: Vec<DeclaredNotice>,
) -> DesiredState {
    let everywhere = Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::default(),
        estate: None,
        slots_per_bank: None,
        workspaces,
        resources,
        notices,
    };
    let personal = Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::of_class(MachineClass::Personal),
        estate: None,
        slots_per_bank: None,
        workspaces: Vec::new(),
        resources: Vec::new(),
        notices: Vec::new(),
    };

    DesiredState::of(
        vec![
            ResolvedConfiguration::read(
                ConfigurationName::from("everywhere.dotconfig.json"),
                everywhere,
                location.clone(),
                &estate_roots(),
            )
            .unwrap_or_else(|refusal| panic!("{refusal}")),
            ResolvedConfiguration::read(
                ConfigurationName::from("personal.dotconfig.json"),
                personal,
                location,
                &estate_roots(),
            )
            .unwrap_or_else(|refusal| panic!("{refusal}")),
        ],
        rendered(manifest_for(MachineClass::Personal)),
        &home_directory_path(),
    )
    .expect("a set holding one configuration for every machine and one for this class")
}
