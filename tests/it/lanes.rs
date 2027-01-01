use {
    crate::{
        declarations::{
            Reporting, content_named, declaring, dotfiles_repository, enacted_signing_in,
            named_repository, plan, reporting_its_version_in_the_second_word,
        },
        fake_machine::{FakeMachine, ScriptedSignIn, Step, dotfiles_repository_path},
    },
    configuration::Requirement,
    configuration::{
        Application, ApplicationName, ApplicationSource, BinaryName, CargoPackage, CargoSource,
        CargoWorkspace, ClaudeMcpServer, Command, EnvironmentVariable, Installer, LinkSource,
        McpScope, McpServerName, Package, PackageCurrency, PackageName, PresenceCheck,
        Registration, ReleasedBinary, Resource, Shell, Symlink, UvToolPackage, UvToolVersion,
        Variable, VariableName, VariableValue, Version, WingetPackage,
    },
    dotfiles_configurator::prerequisite::{SignInStanding, SigningIn},
    dotfiles_configurator::{
        confirmation::{Asking, Confirm, Confirmation},
        convergence::{ApplyOutcome, Enactment, apply::apply},
        currency::{SelfReplacement, own_currency},
        desired_state::ChangeSetResource,
        ending::Convergence,
        machine::{
            release_reading::{ReleaseAsset, ReleaseReading},
            workspace_reading::{MemberReading, WorkspaceReading},
        },
        reporting::RunKind,
    },
    dotfiles_configurator::{
        convergence::{Impediment, UnreadableReason},
        machine::ReadMachine,
    },
    git_names::Commit,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
    },
    url::Url,
};

const RIPGREP_RELEASE: &str = "AliceTools/ripgrep";
const NOTES_REPOSITORY: &str = "Alice/notes";

fn ripgrep() -> ReleasedBinary {
    reporting_its_version_in_the_second_word("rg.exe", RIPGREP_RELEASE)
}

fn released_ripgrep() -> Resource {
    Resource::Application(Application::ReleasedBinary(ripgrep()))
}

fn neovim() -> Resource {
    Resource::Application(Application::Installer(Installer {
        name: ApplicationName::from("Neovim"),
        source: ApplicationSource::Uri {
            uri: Url::parse("https://example.invalid/installer.exe").unwrap(),
            installer_file_name: "Neovim.exe".to_owned(),
        },
        presence_check: PresenceCheck::CommandOnPath {
            command: "Neovim".to_owned(),
        },
    }))
}

fn winget(id: &str) -> Resource {
    Resource::Package(Package::Winget(WingetPackage {
        id: id.into(),
        version: PackageCurrency::Latest,
    }))
}

fn one_entry_of_every_kind() -> Vec<Resource> {
    vec![
        Resource::Repository(named_repository(NOTES_REPOSITORY).into()),
        Resource::Package(Package::Cargo(CargoPackage {
            crate_name: PackageName::try_from("ripgrep").expect("a package name"),
            source: CargoSource::Registry {
                version: PackageCurrency::Latest,
            },
        })),
        winget("Microsoft.PowerShell"),
        winget("Git.Git"),
        neovim(),
        Resource::Package(Package::UvTool(UvToolPackage {
            name: "ruff".into(),
            python: None,
            version: PackageCurrency::Latest,
        })),
        released_ripgrep(),
        Resource::EnvironmentVariable(EnvironmentVariable::Variable(Variable {
            name: VariableName::try_from("EDITOR").unwrap(),
            value: VariableValue::from("nvim"),
        })),
        Resource::Symlink(Symlink {
            source: LinkSource::DotfilesRepository(PathBuf::from("nvim")),
            link_path: PathBuf::from(".config/nvim"),
        }),
        Resource::Registration(Registration::ClaudeMcpServer(ClaudeMcpServer {
            name: McpServerName::from("context7"),
            scope: McpScope::User,
            command: "context7".to_owned(),
            args: vec!["start-mcp-server".to_owned()],
            environment: BTreeMap::new(),
        })),
        Resource::Command(Command {
            shell: Shell::Bash,
            args: vec!["refresh-completions".to_owned()],
            presence_check: None,
        }),
    ]
}

fn machine_lacking_every_entry() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.repository_holds(PathBuf::from("nvim"));
    machine.clone_dotfiles_repository();
    machine.hold_cargo_workspace(
        dotfiles_repository_path(),
        WorkspaceReading {
            revision: Commit::try_from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c")
                .expect("a full commit"),
            members: BTreeMap::from([(
                PackageName::try_from("claude-session").expect("a package name"),
                MemberReading {
                    directory: std::path::PathBuf::from("tools/claude-session"),
                    desired: content_named("what the workspace holds now"),
                    binaries: BTreeSet::from([
                        BinaryName::try_from("claude-session").expect("a binary name")
                    ]),
                },
            )]),
        },
    );
    machine.publish_uv_tool(&"ruff".into(), &UvToolVersion::from("0.6.0".to_owned()));
    machine.publish_release(
        named_repository(RIPGREP_RELEASE),
        ReleaseReading {
            version: Version::try_from("v15.1.0").unwrap(),
            assets: vec![ReleaseAsset {
                name: "ripgrep-windows-x86_64.zip".to_owned(),
                download_url: Url::parse("https://example.invalid/release.zip").unwrap(),
            }],
        },
    );
    machine.publish_a_newer_configurator("10.0.0");
    machine.own_binary_is_executing_and_will_not_release();
    machine
}

async fn applying(machine: &FakeMachine) -> ApplyOutcome {
    applying_also(machine, Vec::new()).await
}

async fn applying_also(machine: &FakeMachine, also_declared: Vec<Resource>) -> ApplyOutcome {
    applying_with(machine, also_declared, &SigningIn::none()).await
}

async fn applying_with(
    machine: &FakeMachine,
    also_declared: Vec<Resource>,
    sign_ins: &SigningIn,
) -> ApplyOutcome {
    let reporting = Reporting::opening(RunKind::Apply);
    let mut declared = one_entry_of_every_kind();
    declared.extend(also_declared);
    let desired_state = declaring(
        declared,
        vec![CargoWorkspace {
            repository: dotfiles_repository(),
        }],
    );

    enacted_signing_in(&desired_state, machine, &reporting, sign_ins).await
}

fn configurator_download() -> String {
    format!("download {}", own_currency().installed_name())
}

fn configurator_install() -> String {
    format!("install {}", own_currency().installed_name())
}

fn ripgrep_download() -> String {
    format!("download {}", ripgrep().installed_name())
}

const WINGET_INSTALLS: [&str; 2] = [
    "winget install Microsoft.PowerShell",
    "winget install Git.Git",
];

struct Journal(Vec<Step>);

impl Journal {
    fn position(&self, step: &Step) -> usize {
        self.0
            .iter()
            .position(|written| written == step)
            .unwrap_or_else(|| panic!("{step:?} is not in {:#?}", self.0))
    }

    fn began(&self, work: &str) -> usize {
        self.position(&Step::Began(work.to_owned()))
    }

    fn ended(&self, work: &str) -> usize {
        self.position(&Step::Ended(work.to_owned()))
    }

    fn holds(&self, work: &str) -> bool {
        self.0.contains(&Step::Began(work.to_owned()))
    }

    fn overlap(&self, first: &str, second: &str) -> bool {
        self.began(first) < self.ended(second) && self.began(second) < self.ended(first)
    }

    fn work(&self) -> Vec<&str> {
        self.0
            .iter()
            .filter_map(|step| match step {
                Step::Began(work) => Some(work.as_str()),
                Step::Ended(_) => None,
            })
            .collect()
    }
}

async fn journal_of_applying(machine: &FakeMachine) -> Journal {
    applying(machine).await;
    Journal(machine.journal())
}

#[tokio::test]
async fn an_estates_sign_in_converges_before_any_entry_begins() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Absent);
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::asking(Asking::Possible)).await;
    let journal = Journal(machine.journal());

    let signed_in = journal.ended("sign in Alice");
    let others: Vec<&str> = journal
        .work()
        .into_iter()
        .filter(|work| !work.starts_with("sign in "))
        .collect();
    assert!(!others.is_empty());
    assert!(
        others.iter().all(|work| journal.began(work) > signed_in),
        "{:#?}",
        journal.0
    );
    assert!(outcome.work.unsigned.is_empty());
}

#[tokio::test]
async fn an_estates_sign_in_left_unconverged_leaves_the_run_unconverged() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Expired);
    machine.signs_in(ScriptedSignIn::OutOfTime);

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::asking(Asking::Possible)).await;

    assert_eq!(outcome.work.unsigned.len(), 1);
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
    assert!(!outcome.work.converged.is_empty());
}

#[tokio::test]
async fn an_account_gh_already_holds_when_a_pass_begins_is_not_asked_to_sign_in() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Held);

    applying_with(&machine, Vec::new(), &SigningIn::asking(Asking::Possible)).await;

    assert!(machine.sign_in_attempts().is_empty());
}

#[tokio::test]
async fn estates_sharing_an_account_ask_it_to_sign_in_once() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Absent);
    installing_an_estate(&machine, "work", "Alice");
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::asking(Asking::Possible)).await;

    assert_eq!(machine.sign_in_attempts().len(), 1);
    assert!(outcome.work.unsigned.is_empty());
}

#[tokio::test]
async fn an_entry_reaching_github_as_an_account_whose_sign_in_cannot_be_assessed_waits_alone() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Held);
    machine.cannot_assess_the_sign_in_of(&estates::Account::try_from("Alice").unwrap());

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::none()).await;

    let unassessed: Vec<String> = outcome
        .left
        .blocked
        .iter()
        .filter(|blocked| {
            matches!(
                &blocked.impediment,
                Impediment::ActualStateUnreadable(UnreadableReason::SignInsUnassessed { .. })
            )
        })
        .map(|blocked| blocked.resource.name())
        .collect();
    assert!(
        unassessed.contains(&Resource::Application(Application::ReleasedBinary(ripgrep())).name()),
        "{:#?}",
        outcome.left.blocked
    );
    assert!(
        outcome
            .work
            .converged
            .iter()
            .any(|resource| resource.reads_github_as().is_none()),
        "{:#?}",
        outcome.work.converged
    );
}

#[tokio::test]
async fn an_estate_linked_during_the_run_has_its_account_signed_in_in_the_next_pass() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Held);
    let linked = machine
        .home_directory()
        .join(".dotconfig")
        .join("estates")
        .join("work");
    machine.holds_path(&dotfiles_repository_path().join("estates").join("work"));
    machine.holds_text_file(
        &linked.join("estate.json"),
        r#"{ "owners": { "Bob": { "tracker": "github" } }, "account": "Bob" }"#,
    );
    machine.signs_in(ScriptedSignIn::As("Bob".to_owned()));

    let outcome = applying_with(
        &machine,
        vec![Resource::Symlink(Symlink {
            source: LinkSource::DotfilesRepository(PathBuf::from("estates").join("work")),
            link_path: PathBuf::from(".dotconfig").join("estates").join("work"),
        })],
        &SigningIn::asking(Asking::Possible),
    )
    .await;

    assert_eq!(machine.sign_in_attempts().len(), 1);
    assert!(Journal(machine.journal()).holds("sign in Bob"));
    assert!(outcome.work.unsigned.is_empty());
}

struct Declining;

impl Confirm for Declining {
    fn confirmation(&self, _question: &str) -> Confirmation {
        Confirmation::Declined
    }
}

async fn declining_after_alice_signs_in() -> (FakeMachine, Reporting, Enactment) {
    let machine = FakeMachine::default();
    machine.publish_release(
        named_repository(RIPGREP_RELEASE),
        ReleaseReading {
            version: Version::try_from("v15.1.0").unwrap(),
            assets: vec![ReleaseAsset {
                name: "ripgrep-windows-x86_64.zip".to_owned(),
                download_url: Url::parse("https://example.invalid/release.zip").unwrap(),
            }],
        },
    );
    installing_alices_estate(&machine, SignInStanding::Absent);
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));
    let desired_state = declaring(
        vec![Resource::Application(
            Application::ReleasedBinary(ripgrep()),
        )],
        Vec::new(),
    );
    let reporting = Reporting::opening(RunKind::Apply);

    let enactment = apply(
        reporting.alone(),
        &desired_state,
        &machine,
        reporting.report(),
        &Declining,
        &SigningIn::asking(Asking::Possible),
        &SelfReplacement::Available,
    )
    .await
    .unwrap();

    (machine, reporting, enactment)
}

#[tokio::test]
async fn a_change_set_first_planned_after_a_sign_in_is_shown_and_asked_before_it_is_enacted() {
    let (machine, _reporting, enactment) = declining_after_alice_signs_in().await;

    assert!(matches!(enactment, Enactment::Declined(_)));
    assert!(
        !machine
            .journal()
            .iter()
            .any(|step| matches!(step, Step::Began(work) if work == &ripgrep_download())),
        "{:#?}",
        machine.journal()
    );
}

fn installing_an_estate(machine: &FakeMachine, estate: &str, account: &str) {
    let estates = machine.home_directory().join(".dotconfig").join("estates");
    let folder = estates.join(estate);
    machine.holds_path(&estates);
    machine.holds_path(&folder);
    machine.holds_text_file(
        &folder.join("estate.json"),
        &format!(r#"{{ "owners": {{ "{account}": {{ "tracker": "github" }} }}, "account": "{account}" }}"#),
    );
}

fn installing_alices_estate(machine: &FakeMachine, standing: SignInStanding) {
    installing_an_estate(machine, "personal", "Alice");
    machine.holds_gh();
    machine.holds_a_sign_in(&estates::Account::try_from("Alice").unwrap(), standing);
}

fn blocked_awaiting_a_sign_in(outcome: &ApplyOutcome) -> Vec<String> {
    outcome
        .left
        .blocked
        .iter()
        .filter(|blocked| {
            matches!(
                blocked.impediment,
                Impediment::Absent(Requirement::SignedIn { .. })
            )
        })
        .map(|blocked| blocked.resource.name())
        .collect()
}

#[tokio::test]
async fn an_entry_reaching_github_waits_on_its_estates_sign_in_while_the_rest_converge() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Absent);

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::none()).await;

    let waiting = blocked_awaiting_a_sign_in(&outcome);
    assert!(
        waiting.contains(&Resource::Application(Application::ReleasedBinary(ripgrep())).name()),
        "{waiting:#?}"
    );
    assert!(
        outcome
            .work
            .converged
            .iter()
            .any(|resource| resource.reads_github_as().is_none()),
        "{:#?}",
        outcome.work.converged
    );
    assert!(
        outcome
            .work
            .converged
            .iter()
            .all(|resource| resource.reads_github_as().is_none()),
        "{:#?}",
        outcome.work.converged
    );
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[tokio::test]
async fn an_entry_reaching_github_as_an_estates_account_gh_holds_converges() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Held);

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::none()).await;

    assert!(blocked_awaiting_a_sign_in(&outcome).is_empty());
    assert!(
        outcome
            .work
            .converged
            .iter()
            .any(|resource| resource.reads_github_as().is_some())
    );
}

#[tokio::test]
async fn an_entry_reaching_github_converges_in_the_pass_after_its_estates_sign_in() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Expired);
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));
    let sign_ins = SigningIn::asking(Asking::Possible);

    let outcome = applying_with(&machine, Vec::new(), &sign_ins).await;

    assert!(outcome.work.unsigned.is_empty());
    assert!(blocked_awaiting_a_sign_in(&outcome).is_empty());
    assert!(
        outcome
            .work
            .converged
            .iter()
            .any(|resource| resource.reads_github_as().is_some())
    );
}

#[tokio::test]
async fn an_entry_reaching_github_alone_converges_on_the_sign_in_its_apply_made() {
    let machine = FakeMachine::default();
    machine.publish_release(
        named_repository(RIPGREP_RELEASE),
        ReleaseReading {
            version: Version::try_from("v15.1.0").unwrap(),
            assets: vec![ReleaseAsset {
                name: "ripgrep-windows-x86_64.zip".to_owned(),
                download_url: Url::parse("https://example.invalid/release.zip").unwrap(),
            }],
        },
    );
    installing_alices_estate(&machine, SignInStanding::Absent);
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));
    let sign_ins = SigningIn::asking(Asking::Possible);
    let desired_state = declaring(
        vec![Resource::Application(
            Application::ReleasedBinary(ripgrep()),
        )],
        Vec::new(),
    );

    let outcome = enacted_signing_in(
        &desired_state,
        &machine,
        &Reporting::opening(RunKind::Apply),
        &sign_ins,
    )
    .await;

    assert!(
        outcome.left.blocked.is_empty(),
        "{:#?}",
        outcome.left.blocked
    );
    assert_eq!(outcome.work.converged.len(), 1);
}

#[tokio::test]
async fn a_plan_lists_the_replacement_of_the_running_build_before_every_other_change() {
    let mut desired_state = declaring(one_entry_of_every_kind(), Vec::new());
    desired_state.resources.reverse();

    let (change_set, _) = plan(
        &desired_state,
        &machine_lacking_every_entry(),
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert!(
        change_set.changes.len() > 1 && change_set.changes[0].resource.replaces_the_running_build(),
        "{:#?}",
        change_set.changes
    );
}

#[tokio::test]
async fn the_running_configurator_is_replaced_before_any_other_entry_begins() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let replaced = journal.ended(&configurator_install());
    let others: Vec<&str> = journal
        .work()
        .into_iter()
        .filter(|work| *work != configurator_download() && *work != configurator_install())
        .collect();
    assert!(
        others.iter().all(|work| journal.began(work) > replaced),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn repositories_are_cloned_after_the_replacement_and_before_any_download_or_lane() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let cloned = journal.ended(&format!("clone {NOTES_REPOSITORY}"));
    assert!(
        journal.began(&format!("clone {NOTES_REPOSITORY}"))
            > journal.ended(&configurator_install())
    );
    let later: Vec<&str> = journal
        .work()
        .into_iter()
        .filter(|work| {
            !work.starts_with("clone ")
                && *work != configurator_download()
                && *work != configurator_install()
        })
        .collect();
    assert!(
        later.iter().all(|work| journal.began(work) > cloned),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn a_declared_command_runs_only_once_every_other_entry_has_ended() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let command = journal.began("command refresh-completions");
    let others: Vec<&str> = journal
        .work()
        .into_iter()
        .filter(|work| !work.starts_with("command "))
        .collect();
    assert!(
        others.iter().all(|work| journal.ended(work) < command),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn the_downloads_overlap_one_another() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    assert!(
        journal.overlap("download Neovim", &ripgrep_download()),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn every_download_ends_before_any_lane_begins() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let downloaded = journal
        .ended("download Neovim")
        .max(journal.ended(&ripgrep_download()));
    for first_of_a_lane in [
        "cargo build",
        "winget source update",
        "uv ruff",
        "set EDITOR",
    ] {
        assert!(
            journal.began(first_of_a_lane) > downloaded,
            "{first_of_a_lane}: {:#?}",
            journal.0
        );
    }
}

#[tokio::test]
async fn the_lanes_run_alongside_one_another() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    assert!(
        journal.overlap("cargo build", "winget source update")
            && journal.overlap("cargo build", "uv ruff")
            && journal.overlap("winget source update", "uv ruff"),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn winget_updates_its_sources_before_any_winget_install_begins() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let updated = journal.ended("winget source update");
    assert!(
        WINGET_INSTALLS
            .iter()
            .all(|install| journal.began(install) > updated),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn winget_updates_its_sources_once_however_many_packages_it_installs() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let updates = journal
        .work()
        .into_iter()
        .filter(|work| *work == "winget source update")
        .count();
    assert_eq!(updates, 1, "{:#?}", journal.0);
}

#[tokio::test]
async fn the_winget_installs_run_alongside_one_another() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    assert!(
        journal.overlap(WINGET_INSTALLS[0], WINGET_INSTALLS[1]),
        "{:#?}",
        journal.0
    );
}

#[tokio::test]
async fn the_configurators_own_installers_begin_only_once_every_winget_install_has_ended() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    let installing = journal.began("install Neovim");
    assert!(
        WINGET_INSTALLS
            .iter()
            .all(|install| journal.ended(install) < installing),
        "{:#?}",
        journal.0
    );
}

fn declared(resource: &ChangeSetResource) -> Option<&Resource> {
    match resource {
        ChangeSetResource::Declared(resource) => Some(resource.declared()),
        ChangeSetResource::Member(_) => None,
        #[cfg(target_family = "windows")]
        ChangeSetResource::CargoBinariesFirst => None,
    }
}

#[tokio::test]
async fn a_download_that_fails_fails_its_entry_without_installing_it() {
    let machine = machine_lacking_every_entry();
    machine.make_downloading_fail("Neovim");

    let outcome = applying(&machine).await;

    let failed: Vec<Option<&Resource>> = outcome
        .work
        .failed
        .iter()
        .map(|failure| declared(&failure.resource))
        .collect();
    assert_eq!(failed, vec![Some(&neovim())]);
    assert!(!Journal(machine.journal()).holds("install Neovim"));
}

#[tokio::test]
async fn a_download_that_fails_still_lets_every_other_download_install() {
    let machine = machine_lacking_every_entry();
    machine.make_downloading_fail("Neovim");

    let outcome = applying(&machine).await;

    assert!(
        outcome
            .work
            .converged
            .iter()
            .any(|resource| declared(resource) == Some(&released_ripgrep())),
        "{outcome:#?}"
    );
}

#[tokio::test]
async fn winget_sources_that_fail_to_update_still_let_every_winget_install_converge() {
    let machine = machine_lacking_every_entry();
    machine.make_winget_sources_fail_to_update();

    let outcome = applying(&machine).await;

    assert!(
        [winget("Microsoft.PowerShell"), winget("Git.Git")]
            .iter()
            .all(|wanted| outcome
                .work
                .converged
                .iter()
                .any(|resource| declared(resource) == Some(wanted))),
        "{outcome:#?}"
    );
}

#[tokio::test]
async fn an_entry_that_fails_in_one_lane_lets_every_other_lane_finish() {
    let unpublished = Resource::Package(Package::UvTool(UvToolPackage {
        name: "unpublished".into(),
        python: None,
        version: PackageCurrency::Latest,
    }));

    let outcome = applying_also(&machine_lacking_every_entry(), vec![unpublished.clone()]).await;

    let failed: Vec<Option<&Resource>> = outcome
        .work
        .failed
        .iter()
        .map(|failure| declared(&failure.resource))
        .collect();
    assert_eq!(failed, vec![Some(&unpublished)], "{outcome:#?}");
    assert_eq!(
        outcome.work.converged.len() + outcome.work.held.len(),
        one_entry_of_every_kind().len() + ["claude-session", "the configurator"].len(),
        "{outcome:#?}"
    );
}

async fn applying_nothing_beside_an_estate_of(account: &str, assessable: bool) -> ApplyOutcome {
    let machine = FakeMachine::default();
    machine.holds_gh();
    installing_an_estate(&machine, "work", account);
    let account = estates::Account::try_from(account).unwrap();
    machine.holds_a_sign_in(&account, SignInStanding::Held);
    if !assessable {
        machine.cannot_assess_the_sign_in_of(&account);
    }
    enacted_signing_in(
        &declaring(Vec::new(), Vec::new()),
        &machine,
        &Reporting::opening(RunKind::Apply),
        &SigningIn::none(),
    )
    .await
}

#[tokio::test]
async fn an_apply_with_a_sign_in_it_could_not_assess_is_unconverged_naming_it() {
    let assessed = applying_nothing_beside_an_estate_of("Stranger", true).await;
    let outcome = applying_nothing_beside_an_estate_of("Stranger", false).await;

    assert_eq!(
        assessed.convergence(),
        Convergence::Converged,
        "{assessed:#?}"
    );
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
    let named: Vec<String> = outcome
        .work
        .unassessed
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        named.len() == 1 && named[0].contains("Stranger") && named[0].contains("work"),
        "{named:#?}"
    );
}

#[tokio::test]
async fn declining_after_a_sign_in_says_the_sign_in_stays() {
    let (_machine, reporting, enactment) = declining_after_alice_signs_in().await;

    assert!(matches!(enactment, Enactment::Declined(_)));
    let shown = reporting.shown();
    assert!(shown.contains("sign-in of Alice stays"), "{shown}");
    assert!(
        !shown.contains("Nothing on this machine was changed"),
        "{shown}"
    );
}

#[tokio::test]
async fn an_apply_checks_an_accounts_sign_in_once_in_each_pass() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Held);

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::none()).await;

    assert!(outcome.work.passes > 1);
    assert_eq!(machine.sign_in_checks().len(), outcome.work.passes);
}

#[tokio::test]
async fn an_account_signed_in_for_another_estate_is_not_asked_for_again() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Absent);
    installing_an_estate(&machine, "work", "Bob");
    machine.signs_in(ScriptedSignIn::As("Bob".to_owned()));
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));

    let outcome = applying_with(&machine, Vec::new(), &SigningIn::asking(Asking::Possible)).await;

    assert_eq!(machine.sign_in_attempts().len(), 2);
    assert!(outcome.work.unsigned.is_empty());
}

async fn applying_beside_an_unreadable_estate() -> ApplyOutcome {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Held);
    installing_an_estate(&machine, "work", "not a login");
    applying_with(&machine, Vec::new(), &SigningIn::none()).await
}

#[tokio::test]
async fn an_apply_whose_sign_ins_cannot_be_checked_is_unconverged_naming_the_estate() {
    let outcome = applying_beside_an_unreadable_estate().await;

    let unread = outcome
        .work
        .estate_unread
        .as_ref()
        .expect("an unread estate");
    assert!(unread.estate.ends_with("work"), "{unread:?}");
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[tokio::test]
async fn sign_ins_that_cannot_be_checked_block_only_what_reaches_github() {
    let outcome = applying_beside_an_unreadable_estate().await;

    assert!(!outcome.work.converged.is_empty());
    assert!(
        outcome
            .work
            .converged
            .iter()
            .all(|resource| resource.reads_github_as().is_none()),
        "{:#?}",
        outcome.work.converged
    );
    assert!(
        outcome
            .left
            .blocked
            .iter()
            .any(|blocked| blocked.resource.name()
                == Resource::Application(Application::ReleasedBinary(ripgrep())).name()),
        "{:#?}",
        outcome.left.blocked
    );
}
