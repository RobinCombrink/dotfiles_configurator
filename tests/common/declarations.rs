use {
    crate::fake_machine::{
        FakeMachine, dotfiles_repository_path, home_directory_path, repositories_root,
        repositories_root_path,
    },
    cargo_workspace::Fingerprint,
    configuration::{
        Application, ApplicationName, ApplicationSource, ArchiveEntry, AssetPattern,
        BUILD_GENERATION, BinaryName, CargoPackage, CargoSource, CargoWorkspace, ClaudeMcpServer,
        Configuration, ConfigurationName, CrateVersion, DartPackage, DartReference, DartSource,
        DeclaredNotice, DotnetToolPackage, DotnetToolVersion, EnvironmentVariable,
        EstateDeclaration, EstateName, GitHubRepository, Host, Installer, Labels, LinkSource,
        MachineClass, MachineManifest, McpScope, McpServerName, Migration, Package,
        PackageCurrency, PackageName, PathInRepository, PresenceCheck, RecordedSource,
        Registration, ReleasedBinary, RenderedManifest, RepositoryName, Resource,
        SearchPathDirectory, SearchPathEntry, Selector, SlotsPerBank, Symlink, UvToolPackage,
        UvToolVersion, Variable, VariableName, VariableValue, Version, VersionWord, WingetPackage,
        WithinTheRepository,
    },
    dotfiles_configurator::{
        apply_lock::ApplyLock,
        configuration_source::{AbsoluteDirectory, ConfigurationSource, load_desired_state},
        confirmation::Operator,
        convergence::{self, ApplyOutcome, ChangeSet, Enactment, SourceReadings, apply::apply},
        currency::SelfReplacement,
        desired_state::{
            ChangeSetResource, DesiredState, EstateRoots, ResolvedConfiguration, SourceLocation,
        },
        machine::{
            ReadMachine,
            local::git::{Credential, GitConfiguration},
            release_reading::{ReleaseAsset, ReleaseReading},
            workspace_reading::{MemberReading, WorkspaceReading},
        },
        pinned_source::{PlannedSources, pinned_planning},
        prerequisite::{SignInCheck, SigningIn},
        reporting::{
            Audience, Entry, EntryChange, EntryStatus, Remark, Reported, RunKind, RunReport,
            Screen, Tally,
        },
    },
    estates::{Estates, ReadAnswer},
    git_names::Commit,
    std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        hash::{DefaultHasher, Hash, Hasher},
        num::NonZeroUsize,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    },
    tempfile::TempDir,
    url::Url,
};

#[derive(Debug, Clone, Default)]
struct Transcript {
    shown: Arc<Mutex<Vec<Reported>>>,
    logged: Arc<Mutex<Vec<Reported>>>,
}

impl Audience for Transcript {
    fn shown(&mut self, reported: &Reported) {
        self.shown
            .lock()
            .expect("a transcript nothing panicked while writing to")
            .push(reported.clone());
    }

    fn logged(&mut self, reported: &Reported) {
        self.logged
            .lock()
            .expect("a transcript nothing panicked while writing to")
            .push(reported.clone());
    }
}

pub struct Reporting {
    alone: ApplyLock,
    _logs: TempDir,
    report: RunReport,
    transcript: Transcript,
}

impl Reporting {
    pub fn opening(kind: RunKind) -> Self {
        let logs = tempfile::tempdir().expect("a directory to write run logs into");
        let transcript = Transcript::default();
        let report = RunReport::open_showing(
            logs.path(),
            kind,
            Screen::Lines(Box::new(transcript.clone())),
        )
        .expect("a run log");
        Self {
            alone: ApplyLock::taken(logs.path()).expect("an apply lock nothing else takes"),
            _logs: logs,
            report,
            transcript,
        }
    }

    pub fn alone(&self) -> &ApplyLock {
        &self.alone
    }

    pub fn report(&self) -> &RunReport {
        &self.report
    }

    pub fn shown(&self) -> Vec<Reported> {
        self.transcript
            .shown
            .lock()
            .expect("a transcript nothing panicked while writing to")
            .clone()
    }

    pub fn logged(&self) -> Vec<Reported> {
        self.transcript
            .logged
            .lock()
            .expect("a transcript nothing panicked while writing to")
            .clone()
    }

    pub fn states_by_entry(&self) -> Vec<(Entry, Vec<EntryStatus>)> {
        let mut states: Vec<(Entry, Vec<EntryStatus>)> = Vec::new();
        for reported in self.shown() {
            let Reported::Became(EntryChange { entry, status }) = reported else {
                continue;
            };
            match states.iter_mut().find(|(known, _)| *known == entry) {
                Some((_, held)) => held.push(status),
                None => states.push((entry, vec![status])),
            }
        }
        states
    }

    pub fn proposed(&self) -> ChangeSet {
        self.shown()
            .into_iter()
            .find_map(|reported| match reported {
                Reported::Proposed(change_set) => Some(*change_set),
                _ => None,
            })
            .expect("a run shows its change set")
    }

    pub fn remarks(&self) -> Vec<Remark> {
        self.shown()
            .into_iter()
            .filter_map(|reported| match reported {
                Reported::Remarked(remark) => Some(remark),
                _ => None,
            })
            .collect()
    }

    pub fn tally(&self) -> Tally {
        match self.shown().pop() {
            Some(Reported::Tallied(tally)) => tally,
            last => panic!("a run closes on its tally, not on {last:?}"),
        }
    }
}

pub fn on_a_runtime<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(work)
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

pub fn on_a_workstation(class: MachineClass) -> Labels {
    Labels {
        class,
        host: Host::Workstation,
    }
}

pub fn manifest_for(machine: MachineClass) -> MachineManifest {
    MachineManifest {
        labels: on_a_workstation(machine),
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

pub fn write_configurations(beneath: &Path, documents: &[String]) -> PathBuf {
    let checkout = tempfile::tempdir_in(beneath)
        .expect("a directory to write a checkout into")
        .keep();
    let directory = checkout.join("config");
    fs::create_dir_all(&directory).expect("a directory for the configurations");
    fs::create_dir_all(checkout.join(".git")).expect("a checkout");

    for (position, contents) in documents.iter().enumerate() {
        fs::write(
            directory.join(format!("{position:02}.dotconfig.json")),
            contents,
        )
        .expect("a configuration written");
    }

    directory
}

pub const RIPGREP: &str = "BurntSushi/ripgrep";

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

pub fn neovim() -> ApplicationName {
    ApplicationName::from("Neovim")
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

pub fn links_converged_in(change_set: &ChangeSet) -> Vec<&Path> {
    change_set
        .converged
        .iter()
        .filter_map(|resource| match resource {
            ChangeSetResource::Declared(resource) => match resource.declared() {
                Resource::Symlink(symlink) => Some(symlink.link_path.as_path()),
                _ => None,
            },
            _ => None,
        })
        .collect()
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

pub fn document_for_every_machine(also_declaring: &str, resources: &str) -> String {
    format!(
        r#"{{
            "version": "{BUILD_GENERATION}",
            "applies_to": {{}},
            "slots_per_bank": 2,
            {also_declaring}
            "resources": [{resources}]
        }}"#
    )
}

pub const GITCONFIG_LINK: &str = r#"{
    "kind": "symlink", "source_path": "gitconfig/.gitconfig", "link_path": ".gitconfig"
}"#;

pub const THE_PERSONAL_ESTATE: &str =
    r#""estate": { "name": "personal", "folder": "estates/personal" },"#;

pub fn hold_the_personal_estate_in(checkout: &Path, machine: &FakeMachine) {
    let folder = checkout.join("estates").join("personal");
    fs::create_dir_all(&folder).expect("a folder for the estate");
    fs::write(
        folder.join("estate.json"),
        r#"{ "owners": { "Alice": {} }, "account": "Alice" }"#,
    )
    .expect("an estate file written");
    machine.add_own_file(folder);
}

pub fn checkout_around(configurations: &Path) -> &Path {
    configurations
        .parent()
        .expect("configurations are written into a directory of a checkout")
}

pub fn source_named_in(working_directory: &Path, directory: &Path) -> ConfigurationSource {
    ConfigurationSource::named(
        &format!("local:{}", directory.display()),
        &AbsoluteDirectory::of(working_directory.to_path_buf())
            .expect("a temporary directory is absolute"),
    )
    .expect("a local source names a directory")
}

pub async fn loaded_for_a_personal_machine(
    source: ConfigurationSource,
    machine: &FakeMachine,
) -> DesiredState {
    let pinned = pinned_planning(&[source], machine, &mut SignInCheck::made_on(machine))
        .await
        .unwrap_or_else(|unpinned| panic!("{unpinned}"));
    let PlannedSources::Pinned(sources) = pinned else {
        panic!("a local source waits for no sign-in");
    };
    load_desired_state(
        &sources,
        manifest_for(MachineClass::Personal).labels,
        &repositories_root(),
        machine.home_directory(),
    )
    .await
    .unwrap_or_else(|refusal| panic!("{refusal}"))
}

pub fn winget_package_at(id: &str, version: &str) -> Resource {
    Resource::Package(Package::Winget(WingetPackage {
        id: id.into(),
        version: PackageCurrency::Exactly(version.into()),
    }))
}

pub const SHFMT: &str = "mvdan.shfmt";

pub fn shfmt_behind_what_winget_offers() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.install_winget_package_at(&SHFMT.into(), &"3.13.1".into());
    machine.offer_winget_upgrade(&SHFMT.into(), &"3.14.1".into());
    machine
}

pub const SERENA: &str = "serena-agent";

pub fn publish_serena_at_1_7_0(machine: &FakeMachine) {
    machine.publish_uv_tool(
        &SERENA.to_owned().into(),
        &UvToolVersion::from("1.7.0".to_owned()),
    );
}

pub fn uv_tool(name: &str) -> Resource {
    uv_tool_kept_at(name, PackageCurrency::Latest)
}

pub fn uv_tool_at(name: &str, version: &str) -> Resource {
    uv_tool_kept_at(
        name,
        PackageCurrency::Exactly(UvToolVersion::from(version.to_owned())),
    )
}

fn uv_tool_kept_at(name: &str, version: PackageCurrency<UvToolVersion>) -> Resource {
    Resource::Package(Package::UvTool(UvToolPackage {
        name: name.to_owned().into(),
        python: None,
        version,
    }))
}

pub fn dotnet_tool(id: &str) -> Resource {
    dotnet_tool_kept_at(id, PackageCurrency::Latest)
}

pub fn dotnet_tool_at(id: &str, version: &str) -> Resource {
    dotnet_tool_kept_at(id, PackageCurrency::Exactly(dotnet_version(version)))
}

fn dotnet_tool_kept_at(id: &str, version: PackageCurrency<DotnetToolVersion>) -> Resource {
    Resource::Package(Package::DotnetTool(DotnetToolPackage {
        id: id.to_owned().into(),
        version,
    }))
}

pub fn dotnet_version(version: &str) -> DotnetToolVersion {
    DotnetToolVersion::try_from(version).expect("a version")
}

pub fn cargo_package_at(crate_name: &str, version: &str) -> Resource {
    Resource::Package(Package::Cargo(CargoPackage {
        crate_name: package(crate_name),
        source: CargoSource::Registry {
            version: PackageCurrency::Exactly(crate_version(version)),
        },
    }))
}

pub fn crate_version(version: &str) -> CrateVersion {
    CrateVersion::try_from(version).expect("a version")
}

pub fn coderabbit_findings() -> DartPackage {
    DartPackage {
        name: "coderabbit_findings".to_owned().into(),
        source: DartSource::Git {
            url: "https://github.com/Alice/dotfiles.git".to_owned().into(),
            path: "tools/coderabbit-findings".to_owned().into(),
            reference: DartReference::from("main"),
        },
    }
}

pub fn machine_running_what_dart_installs() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.hold_user_search_path_entry(machine.dart_locations().binaries());
    machine
}

pub fn serena() -> ClaudeMcpServer {
    ClaudeMcpServer {
        name: McpServerName::from("serena"),
        scope: McpScope::User,
        command: "serena".to_owned(),
        arguments: vec!["start-mcp-server".to_owned()],
        environment: BTreeMap::from([("MCP_LOG_LEVEL".to_owned(), "info".to_owned())]),
    }
}

pub fn serena_started_for_an_ide() -> ClaudeMcpServer {
    ClaudeMcpServer {
        arguments: ["start-mcp-server", "--context", "ide"]
            .map(str::to_owned)
            .to_vec(),
        ..serena()
    }
}

pub fn claude_registration(server: ClaudeMcpServer) -> Resource {
    Resource::Registration(Registration::ClaudeMcpServer(server))
}

pub fn variable_named(name: &str) -> VariableName {
    VariableName::try_from(name).expect("a name a configuration may set")
}

pub fn environment_variable(name: &str, value: &str) -> Resource {
    Resource::EnvironmentVariable(EnvironmentVariable::Variable(Variable {
        name: variable_named(name),
        value: VariableValue::from(value),
    }))
}

pub fn search_path_entry(directory: SearchPathDirectory) -> Resource {
    Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(SearchPathEntry {
        directory,
    }))
}

pub fn search_path_entry_under_home(path: &str) -> Resource {
    search_path_entry(SearchPathDirectory::Home {
        path: PathBuf::from(path),
    })
}

pub fn repository(owner_and_name: &str) -> Resource {
    Resource::Repository(named_repository(owner_and_name).into())
}

pub fn symlink_from_a_declared_repository(
    owner_and_name: &str,
    path: &str,
    link_path: &str,
) -> Resource {
    Resource::Symlink(Symlink {
        source: LinkSource::DeclaredRepository(PathInRepository {
            repository: named_repository(owner_and_name),
            path: WithinTheRepository::try_from(PathBuf::from(path))
                .expect("a path within the repository"),
        }),
        link_path: PathBuf::from(link_path),
    })
}

pub fn clone_directory_of(owner_and_name: &str) -> PathBuf {
    let repository = named_repository(owner_and_name);
    let estate = match repository.owner.as_declared() {
        "Employer" | "Vendor" => "work",
        _ => "personal",
    };
    repositories_root_path()
        .join(estate)
        .join(repository.repository.as_ref())
}

pub const WORKSPACE_REVISION: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";
pub const EARLIER_WORKSPACE_REVISION: &str = "1b9e0c1d2f3a4b5c6d7e8f90a1b2c3d4e5f60718";
pub const UNKNOWN_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";
pub const HELD_NOW: &str = "what the workspace holds now";
pub const HELD_BEFORE: &str = "what the workspace held before";

pub fn building_the_dotfiles_workspace(resources: Vec<Resource>) -> DesiredState {
    declaring(resources, vec![CargoWorkspace::from(dotfiles_repository())])
}

pub fn hold_the_workspace(machine: &FakeMachine, crate_names: &[&str]) {
    let members: Vec<(&str, &str)> = crate_names.iter().map(|name| (*name, HELD_NOW)).collect();
    machine.hold_cargo_workspace(
        dotfiles_repository_path(),
        workspace_at(WORKSPACE_REVISION, &members),
    );
}

pub fn machine_with_the_workspace_cloned(crate_names: &[&str]) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    hold_the_workspace(&machine, crate_names);
    machine
}

pub fn hold_a_binary_built_from(machine: &FakeMachine, binary: &str, revision: &str) {
    machine.hold_cargo_binary(binary, format!("{binary} {revision}\n"));
}

pub fn machine_with_stop_gate_installed() -> FakeMachine {
    let machine = machine_with_the_workspace_cloned(&["stop-gate"]);
    hold_a_binary_built_from(&machine, "stop-gate", WORKSPACE_REVISION);
    machine
}

pub fn hold_a_binary_an_earlier_build_left(machine: &FakeMachine, binary: &str) {
    machine.hold_commit_in_clone(
        dotfiles_repository_path(),
        commit(EARLIER_WORKSPACE_REVISION),
    );
    hold_a_binary_built_from(machine, binary, EARLIER_WORKSPACE_REVISION);
}

pub fn hold_cargos_record_of(
    machine: &FakeMachine,
    crate_name: &str,
    installed_from: &GitHubRepository,
) {
    machine.hold_install_record(
        &package(crate_name),
        installed_from,
        &commit(WORKSPACE_REVISION),
        &[BinaryName::try_from(crate_name).expect("a binary name")],
    );
}

pub fn content_held_now() -> Fingerprint {
    content_named(HELD_NOW)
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
