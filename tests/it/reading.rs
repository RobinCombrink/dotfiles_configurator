use {
    crate::{
        declarations::{
            Reporting, cargo_package, declaring, enacted, named_repository,
            read_from_alice_and_her_employer,
            read_from_alice_and_the_configuration_of_the_work_estate,
            reporting_its_version_in_the_second_word, winget_package,
        },
        fake_machine::{FakeMachine, filesystem_root, repositories_root},
    },
    configuration::{
        Application, BUILD_GENERATION, BinaryName, CargoWorkspace, CloneDepth, EstateName,
        GitHubRepository, Package, PackageCurrency, PackageName, RepositoryClone, RepositoryName,
        Resource, UvToolPackage, Version,
    },
    dotfiles_configurator::{
        configuration_source::AbsoluteDirectory,
        confirmation::{Asking, Operator},
        convergence::plan,
        currency::{SelfReplacement, own_release_repository},
        desired_state::{ChangeSetResource, DesiredState},
        machine::{
            ReadInvocation,
            release_reading::ReleaseReading,
            workspace_reading::{Fingerprint, MemberReading, ObjectHash, WorkspaceReading},
        },
        newer_build::{Loaded, load_after_updating_if_it_must},
        pinned_source::PinnedSource,
        reporting::RunKind,
    },
    estates::{Reach, ReadAnswer},
    git_names::Commit,
    machine_manifest_document::{Host, Labels, MachineClass},
    std::{
        collections::{BTreeMap, BTreeSet},
        num::NonZeroU32,
    },
};

fn desired_state(resources: Vec<Resource>) -> DesiredState {
    declaring(resources, Vec::new())
}

#[tokio::test]
async fn many_packages_from_one_manager_ask_it_once() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(vec![
        winget_package("Microsoft.PowerShell"),
        winget_package("Git.Git"),
        winget_package("Neovim.Neovim"),
    ]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        machine.times_read(&ReadInvocation::WingetInstalledPackages),
        1
    );
}

#[tokio::test]
async fn each_manager_is_asked_once_when_several_are_declared_against() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(vec![
        winget_package("Microsoft.PowerShell"),
        cargo_package("committed"),
        winget_package("Git.Git"),
        cargo_package("stop-gate"),
    ]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        machine.times_read(&ReadInvocation::WingetInstalledPackages),
        1
    );
    assert_eq!(machine.times_read(&ReadInvocation::CargoInstalledCrates), 1);
}

#[tokio::test]
async fn a_manager_nothing_is_declared_against_is_never_asked() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(vec![winget_package("Microsoft.PowerShell")]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(machine.times_read(&ReadInvocation::CargoInstalledCrates), 0);
    assert_eq!(machine.times_read(&ReadInvocation::UvInstalledTools), 0);
    assert_eq!(machine.times_read(&ReadInvocation::UvOutdatedTools), 0);
}

fn uv_tool(name: &str) -> Resource {
    Resource::Package(Package::UvTool(UvToolPackage {
        name: name.into(),
        python: None,
        version: PackageCurrency::Latest,
    }))
}

#[tokio::test]
async fn many_uv_tools_ask_uv_once_for_what_it_holds_and_once_for_what_is_behind() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(vec![uv_tool("serena-agent"), uv_tool("ruff")]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(machine.times_read(&ReadInvocation::UvInstalledTools), 1);
    assert_eq!(machine.times_read(&ReadInvocation::UvOutdatedTools), 1);
}

#[tokio::test]
async fn a_package_whose_manager_is_absent_leaves_that_manager_unasked() {
    let machine = FakeMachine::default();
    machine.remove_tool(configuration::Tool::Winget);
    let desired_state = desired_state(vec![winget_package("Microsoft.PowerShell")]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        machine.times_read(&ReadInvocation::WingetInstalledPackages),
        0
    );
}

fn workspace_holding(crate_names: &[&str]) -> WorkspaceReading {
    WorkspaceReading {
        revision: Commit::try_from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c")
            .expect("a full commit"),
        members: crate_names
            .iter()
            .map(|crate_name| {
                (
                    PackageName::try_from(*crate_name).expect("a package name"),
                    MemberReading {
                        directory: std::path::Path::new("tools").join(crate_name),
                        desired: Fingerprint {
                            crate_subtree: ObjectHash::from(*crate_name),
                            workspace_bindings: BTreeMap::new(),
                            lock_closure: ObjectHash::from("the lock closure"),
                            dependency_subtrees: BTreeMap::new(),
                        },
                        binaries: BTreeSet::from([
                            BinaryName::try_from(*crate_name).expect("a binary name")
                        ]),
                    },
                )
            })
            .collect(),
    }
}

#[tokio::test]
async fn every_crate_in_one_workspace_opens_its_repository_once() {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    machine.hold_cargo_workspace(
        machine.dotfiles_repository_path().to_path_buf(),
        workspace_holding(&[
            "stop-gate",
            "ci-checks",
            "claude-workspace",
            "session-mining",
        ]),
    );
    let desired_state = declaring(
        Vec::new(),
        vec![CargoWorkspace {
            repository: GitHubRepository {
                owner: github_owner::Owner::try_from("Alice").expect("an owner"),
                repository: RepositoryName::from("dotfiles"),
            },
        }],
    );

    let (change_set, _) = plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(change_set.changes.len(), 4);
    assert_eq!(machine.cargo_workspace_reads().len(), 1);
}

#[tokio::test]
async fn a_configuration_declaring_no_workspace_never_opens_a_repository() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(vec![cargo_package("committed")]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert!(machine.cargo_workspace_reads().is_empty());
}

const WORKSPACE_REVISION: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";
const EARLIER_REVISION: &str = "1b9e0c1d2f3a4b5c6d7e8f90a1b2c3d4e5f60718";
const UNKNOWN_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";

fn crate_names_of<'resource>(
    resources: impl Iterator<Item = &'resource ChangeSetResource>,
) -> Vec<String> {
    resources
        .filter_map(|resource| match resource {
            ChangeSetResource::Declared(resource) => match resource.declared() {
                Resource::Package(Package::Cargo(package)) => Some(package.crate_name.to_string()),
                _ => None,
            },
            ChangeSetResource::Member(member) => Some(member.crate_name().to_string()),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => None,
        })
        .collect()
}

#[tokio::test]
async fn a_member_installs_for_an_absent_or_stale_copy_of_its_own_and_a_shadow_is_only_found() {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    let workspace = machine.dotfiles_repository_path().to_path_buf();
    machine.hold_cargo_workspace(
        workspace.clone(),
        workspace_holding(&[
            "absent",
            "current",
            "behind",
            "unrecorded",
            "unaccounted",
            "unstamped",
            "shadowed",
            "shadowed-and-behind",
        ]),
    );
    machine.hold_cargo_workspace_member_at(
        workspace.clone(),
        Commit::try_from(EARLIER_REVISION).expect("a full commit"),
        PackageName::try_from("behind").expect("a package name"),
        Fingerprint {
            crate_subtree: ObjectHash::from("what behind held before"),
            workspace_bindings: BTreeMap::new(),
            lock_closure: ObjectHash::from("the lock closure"),
            dependency_subtrees: BTreeMap::new(),
        },
    );
    for (binary, build) in [
        ("current", WORKSPACE_REVISION),
        ("behind", EARLIER_REVISION),
        ("unrecorded", "unrecorded"),
        ("unaccounted", UNKNOWN_REVISION),
        ("unstamped", "0.1.0"),
        ("shadowed", WORKSPACE_REVISION),
        ("shadowed-and-behind", EARLIER_REVISION),
    ] {
        machine.hold_cargo_binary(binary, format!("{binary} {build}\n"));
    }
    let elsewhere = filesystem_root().join("tools");
    machine.hold_machine_search_path_entry_first(elsewhere.clone());
    for binary in ["shadowed", "shadowed-and-behind"] {
        machine.hold_binary(
            elsewhere.join(
                BinaryName::try_from(binary)
                    .expect("a binary name")
                    .file_name(),
            ),
            format!("{binary} 1.0.0\n"),
        );
    }
    let desired_state = declaring(
        Vec::new(),
        vec![CargoWorkspace {
            repository: GitHubRepository {
                owner: github_owner::Owner::try_from("Alice").expect("an owner"),
                repository: RepositoryName::from("dotfiles"),
            },
        }],
    );

    let (change_set, _) = plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    let mut installed = crate_names_of(change_set.changes.iter().map(|change| &change.resource));
    installed.sort();
    assert_eq!(
        installed,
        vec![
            "absent",
            "behind",
            "shadowed-and-behind",
            "unaccounted",
            "unrecorded",
            "unstamped"
        ]
    );
    assert_eq!(
        crate_names_of(change_set.found.iter().map(|found| &found.resource)),
        vec!["shadowed"]
    );
}

#[tokio::test]
async fn a_member_is_judged_by_its_binaries_while_cargo_cannot_list_what_it_has_installed() {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    machine.hold_cargo_workspace(
        machine.dotfiles_repository_path().to_path_buf(),
        workspace_holding(&["stop-gate", "sweep"]),
    );
    machine.hold_cargo_binary("stop-gate", format!("stop-gate {WORKSPACE_REVISION}\n"));
    machine.hold_cargo_binary("sweep", format!("sweep {UNKNOWN_REVISION}\n"));
    machine.make_reading_fail(
        ReadInvocation::CargoInstalledCrates,
        "error: failed to parse the install record",
    );
    let desired_state = declaring(
        Vec::new(),
        vec![CargoWorkspace {
            repository: GitHubRepository {
                owner: github_owner::Owner::try_from("Alice").expect("an owner"),
                repository: RepositoryName::from("dotfiles"),
            },
        }],
    );

    let (change_set, _) = plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        (
            crate_names_of(change_set.converged.iter()),
            crate_names_of(change_set.changes.iter().map(|change| &change.resource)),
            crate_names_of(change_set.blocked.iter().map(|blocked| &blocked.resource)),
        ),
        (
            vec!["stop-gate".to_owned()],
            vec!["sweep".to_owned()],
            Vec::new()
        )
    );
}

const RIPGREP: &str = "BurntSushi/ripgrep";

fn released_binary(entry: &str) -> Resource {
    Resource::Application(Application::ReleasedBinary(
        reporting_its_version_in_the_second_word(entry, RIPGREP),
    ))
}

#[tokio::test]
async fn several_binaries_out_of_one_repository_ask_it_for_its_release_once() {
    let machine = FakeMachine::default();
    machine.publish_release(
        named_repository(RIPGREP),
        ReleaseReading {
            version: Version::try_from("15.1.0").unwrap(),
            assets: Vec::new(),
        },
    );
    let desired_state = desired_state(vec![
        released_binary("rg.exe"),
        released_binary("rg-imports.exe"),
    ]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(machine.release_reads(&named_repository(RIPGREP)), 1);
}

#[tokio::test]
async fn a_repository_released_by_an_estates_owner_is_read_once_as_that_estates_account() {
    let machine = FakeMachine::default();
    let from_the_vendor = |entry: &str| {
        Resource::Application(Application::ReleasedBinary(
            reporting_its_version_in_the_second_word(entry, "Vendor/tooling"),
        ))
    };
    let desired_state = read_from_alice_and_her_employer(
        vec![from_the_vendor("tooling.exe")],
        vec![from_the_vendor("tooling-imports.exe")],
    );

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        reads_of(&machine, "Vendor/tooling"),
        (
            1,
            Some((
                "Employer".to_owned(),
                Reach::OwnersEstate(EstateName::try_from("work").expect("an estate name"))
            ))
        )
    );
}

#[tokio::test]
async fn a_strangers_repository_is_read_once_as_the_estate_of_the_one_configuration_declaring_one()
{
    let machine = FakeMachine::default();
    let desired_state = read_from_alice_and_the_configuration_of_the_work_estate(
        vec![released_binary("rg.exe")],
        vec![released_binary("rg-imports.exe")],
    );

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        reads_of(&machine, RIPGREP),
        (
            1,
            Some((
                "Employer".to_owned(),
                Reach::DirectorysEstate(EstateName::try_from("work").expect("an estate name"))
            ))
        )
    );
}

fn reads_of(machine: &FakeMachine, owner_and_name: &str) -> (usize, Option<(String, Reach)>) {
    let repository = named_repository(owner_and_name);
    let read_as = match machine.answer_reading_releases_of(&repository) {
        Some(ReadAnswer::As(reached)) => {
            Some((reached.account().to_string(), reached.reach().clone()))
        }
        Some(ReadAnswer::Anonymous) | None => None,
    };
    (machine.release_reads(&repository), read_as)
}

#[tokio::test]
async fn a_clone_and_a_later_deepening_are_each_read_as_the_account_of_the_owners_estate() {
    let machine = FakeMachine::default();
    let tooling = named_repository("Vendor/tooling");
    let holding = |depth| {
        desired_state(vec![Resource::Repository(RepositoryClone {
            depth,
            ..RepositoryClone::from(tooling.clone())
        })])
    };
    let one_commit = CloneDepth::from(NonZeroU32::MIN);

    for declared in [holding(Some(one_commit)), holding(None)] {
        enacted(&declared, &machine, &Reporting::opening(RunKind::Apply)).await;
    }

    let read_as_the_employer =
        |reads: Vec<(GitHubRepository, ReadAnswer)>| -> Vec<(GitHubRepository, String, Reach)> {
            reads
                .into_iter()
                .map(|(repository, answer)| match answer {
                    ReadAnswer::As(reached) => (
                        repository,
                        reached.account().to_string(),
                        reached.reach().clone(),
                    ),
                    ReadAnswer::Anonymous => panic!("{repository} was read anonymously"),
                })
                .collect()
        };
    let once = vec![(
        tooling,
        "Employer".to_owned(),
        Reach::OwnersEstate(EstateName::try_from("work").expect("an estate name")),
    )];
    assert_eq!(
        (
            read_as_the_employer(machine.clones()),
            read_as_the_employer(machine.deepenings()),
        ),
        (once.clone(), once)
    );
}

#[tokio::test]
async fn the_own_currency_is_read_without_an_account() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(Vec::new());

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        machine.anonymous_release_reads(),
        [own_release_repository()]
    );
}

#[tokio::test]
async fn the_own_currency_is_read_without_an_account_even_where_a_configuration_declares_a_binary_from_its_repository()
 {
    let machine = FakeMachine::default();
    let from_the_configurators_repository = Resource::Application(Application::ReleasedBinary(
        reporting_its_version_in_the_second_word(
            "companion.exe",
            &own_release_repository().to_string(),
        ),
    ));
    let desired_state = read_from_alice_and_the_configuration_of_the_work_estate(
        Vec::new(),
        vec![from_the_configurators_repository],
    );

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(
        machine.anonymous_release_reads(),
        [own_release_repository()]
    );
}

#[tokio::test]
async fn a_configuration_declaring_no_released_binary_never_asks_for_a_release() {
    let machine = FakeMachine::default();
    let desired_state = desired_state(vec![winget_package("Microsoft.PowerShell")]);

    plan(
        &desired_state,
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(machine.release_reads(&named_repository(RIPGREP)), 0);
}

#[tokio::test]
async fn the_newer_build_a_configuration_needs_is_found_without_an_account() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator("999.0.0");
    let checkout = tempfile::tempdir().expect("a directory to hold the configurations");
    std::fs::create_dir(checkout.path().join(".git")).expect("a checkout");
    std::fs::write(
        checkout.path().join("00.dotconfig.json"),
        serde_json::json!({
            "version": BUILD_GENERATION.stepped_by(1).to_string(),
            "applies_to": "everywhere",
            "resources": [],
        })
        .to_string(),
    )
    .expect("a configuration written");
    let source = PinnedSource::in_a_checkout(
        &AbsoluteDirectory::of(checkout.path().to_path_buf()).expect("an absolute directory"),
    )
    .expect("a source inside a checkout");
    let reporting = Reporting::opening(RunKind::Apply);

    let loaded = load_after_updating_if_it_must(
        &SelfReplacement::Available,
        &[source],
        Labels {
            class: MachineClass::Personal,
            host: Host::Workstation,
        },
        &machine,
        &repositories_root(),
        reporting.report(),
        &Operator::of(true, Asking::Impossible).expect("a run answered in advance"),
    )
    .await
    .expect("the newer build is obtained");

    assert!(
        matches!(loaded, Loaded::ObtainedANewerBuild(_)),
        "{loaded:?}"
    );
    assert_eq!(
        machine.anonymous_release_reads(),
        [own_release_repository()]
    );
    assert_eq!(machine.release_reads(&own_release_repository()), 1);
}
