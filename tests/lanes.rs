#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use {
    declarations::{
        Reporting, declaring, dotfiles_repository, enacted_signing_in, named_repository,
        reporting_its_version_in_the_second_word,
    },
    dotfiles_configurator::prerequisite::{
        Prerequisites, SignIn, SignInStanding, SignInsDue, assessed, gh_within,
    },
    dotfiles_configurator::{
        configuration::Requirement, convergence::Impediment, machine::ReadMachine,
    },
    dotfiles_configurator::{
        configuration::{
            Application, ApplicationName, ApplicationSource, BinaryName, CargoPackage, CargoSource,
            CargoWorkspace, ClaudeMcpServer, Command, CrateName, EnvironmentVariable, Installer,
            LinkSource, McpScope, McpServerName, Package, PackageCurrency, PresenceCheck,
            Registration, ReleasedBinary, Resource, Shell, Symlink, UvToolPackage, UvToolVersion,
            Variable, VariableName, VariableValue, WingetPackage,
        },
        confirmation::Asking,
        convergence::ApplyOutcome,
        currency::own_currency,
        desired_state::ChangeSetResource,
        machine::{
            release_reading::{ReleaseAsset, ReleaseReading},
            workspace_reading::{
                Fingerprint, MemberReading, ObjectHash, Revision, WorkspaceReading,
            },
        },
        reporting::RunKind,
        version::Version,
    },
    fake_machine::{FakeMachine, ScriptedSignIn, Step, dotfiles_repository_path},
    machine_manifest_document::EstateName,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
    },
    url::Url,
};

const RIPGREP_RELEASE: &str = "BurntSushi/ripgrep";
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
            crate_name: CrateName::from("ripgrep"),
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
            revision: Revision::from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c"),
            members: BTreeMap::from([(
                CrateName::from("claude-session"),
                MemberReading {
                    desired: Fingerprint {
                        crate_subtree: ObjectHash::from("what the workspace holds now"),
                        workspace_bindings: BTreeMap::new(),
                        lock_closure: ObjectHash::from("the lock closure"),
                        dependency_subtrees: BTreeMap::new(),
                    },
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
    applying_with(machine, also_declared, &SignInsDue::none()).await
}

async fn applying_with(
    machine: &FakeMachine,
    also_declared: Vec<Resource>,
    sign_ins: &SignInsDue,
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
    let account = estates::Account::try_from("sample-account").unwrap();
    machine.signs_in(ScriptedSignIn::As("sample-account".to_owned()));
    let sign_ins = SignInsDue::of(
        &Prerequisites::Ready {
            gh: PathBuf::from("gh"),
            sign_ins: vec![SignIn {
                estate: EstateName::try_from("work").unwrap(),
                account: account.clone(),
                standing: SignInStanding::Absent,
            }],
        },
        Asking::Possible,
    );

    let outcome = applying_with(&machine, Vec::new(), &sign_ins).await;
    let journal = Journal(machine.journal());

    let signed_in = journal.ended(&format!("sign in {account}"));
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
    assert!(outcome.unsigned.is_empty());
}

#[tokio::test]
async fn an_estates_sign_in_left_unconverged_leaves_the_run_unconverged() {
    let machine = machine_lacking_every_entry();
    machine.signs_in(ScriptedSignIn::OutOfTime);
    let sign_ins = SignInsDue::of(
        &Prerequisites::Ready {
            gh: PathBuf::from("gh"),
            sign_ins: vec![SignIn {
                estate: EstateName::try_from("work").unwrap(),
                account: estates::Account::try_from("sample-account").unwrap(),
                standing: SignInStanding::Expired,
            }],
        },
        Asking::Possible,
    );

    let outcome = applying_with(&machine, Vec::new(), &sign_ins).await;

    assert_eq!(outcome.unsigned.len(), 1);
    assert!(!outcome.is_converged());
    assert!(!outcome.converged.is_empty());
}

fn installing_alices_estate(machine: &FakeMachine, standing: SignInStanding) -> SignInsDue {
    let estates = machine.home_directory().join(".dotconfig").join("estates");
    let folder = estates.join("personal");
    machine.holds_path(&estates);
    machine.holds_path(&folder);
    machine.holds_text_file(
        &folder.join("estate.json"),
        r#"{ "owners": { "Alice": { "tracker": "github" } }, "account": "Alice" }"#,
    );
    machine.holds_path(&gh_within(machine.home_directory()));
    let account = estates::Account::try_from("Alice").unwrap();
    machine.holds_a_sign_in(&account, standing);
    SignInsDue::of(
        &assessed(machine).expect("the estate's sign-in is assessed"),
        Asking::Impossible,
    )
}

fn blocked_awaiting_a_sign_in(outcome: &ApplyOutcome) -> Vec<String> {
    outcome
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
    let sign_ins = installing_alices_estate(&machine, SignInStanding::Absent);

    let outcome = applying_with(&machine, Vec::new(), &sign_ins).await;

    let waiting = blocked_awaiting_a_sign_in(&outcome);
    assert!(
        waiting.contains(&Resource::Application(Application::ReleasedBinary(ripgrep())).name()),
        "{waiting:#?}"
    );
    assert!(
        outcome
            .converged
            .iter()
            .any(|resource| resource.reaches_github_as().is_none()),
        "{:#?}",
        outcome.converged
    );
    assert!(
        outcome
            .converged
            .iter()
            .all(|resource| resource.reaches_github_as().is_none()),
        "{:#?}",
        outcome.converged
    );
    assert!(!outcome.is_converged());
}

#[tokio::test]
async fn an_entry_reaching_github_as_an_estates_account_gh_holds_converges() {
    let machine = machine_lacking_every_entry();
    let sign_ins = installing_alices_estate(&machine, SignInStanding::Held);

    let outcome = applying_with(&machine, Vec::new(), &sign_ins).await;

    assert!(blocked_awaiting_a_sign_in(&outcome).is_empty());
    assert!(
        outcome
            .converged
            .iter()
            .any(|resource| resource.reaches_github_as().is_some())
    );
}

#[tokio::test]
async fn an_entry_reaching_github_converges_in_the_pass_after_its_estates_sign_in() {
    let machine = machine_lacking_every_entry();
    installing_alices_estate(&machine, SignInStanding::Expired);
    machine.signs_in(ScriptedSignIn::As("Alice".to_owned()));
    let sign_ins = SignInsDue::of(&assessed(&machine).unwrap(), Asking::Possible);

    let outcome = applying_with(&machine, Vec::new(), &sign_ins).await;

    assert!(outcome.unsigned.is_empty());
    assert!(blocked_awaiting_a_sign_in(&outcome).is_empty());
    assert!(
        outcome
            .converged
            .iter()
            .any(|resource| resource.reaches_github_as().is_some())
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
    let sign_ins = SignInsDue::of(&assessed(&machine).unwrap(), Asking::Possible);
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

    assert!(outcome.blocked.is_empty(), "{:#?}", outcome.blocked);
    assert_eq!(outcome.converged.len(), 1);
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
async fn the_downloads_overlap_one_another_and_end_before_any_lane_begins() {
    let journal = journal_of_applying(&machine_lacking_every_entry()).await;

    assert!(
        journal.overlap("download Neovim", &ripgrep_download()),
        "{:#?}",
        journal.0
    );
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
        .failed
        .iter()
        .map(|failure| declared(&failure.resource))
        .collect();
    assert_eq!(failed, vec![Some(&unpublished)], "{outcome:#?}");
    assert_eq!(
        outcome.converged.len() + outcome.held.len(),
        one_entry_of_every_kind().len() + ["claude-session", "the configurator"].len(),
        "{outcome:#?}"
    );
}
