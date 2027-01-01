use {
    crate::{
        declarations::{
            LAST_KNOWN, ON_THE_REMOTE, Reporting, commit, dotfiles_repository, enacted,
            estate_roots, manifest_for, named_repository, package, plan, planned, rendered,
            workspace_at,
        },
        fake_machine::{
            CargoCommand, FakeMachine, dotfiles_repository_path, home_directory_path,
            repositories_root, repositories_root_path,
        },
    },
    configuration::{
        BUILD_GENERATION, BinaryName, BuildProfile, CargoWorkspace, Configuration,
        ConfigurationName, Host, Identity, Labels, LinkSource, MachineClass, Resource, Selector,
        Symlink, WorkspaceRepository,
    },
    dotfiles_configurator::{
        configuration_source::{AbsoluteDirectory, load_desired_state},
        convergence::{
            Withdrawal,
            apply::{Failure, FailureReason},
        },
        desired_state::{
            ChangeSetResource, ConflictingClaims, DesiredState, ResolvedConfiguration,
            ResolvedWorkspace, ResourceClaim, SourceLocation, SourceTree,
        },
        machine::workspace_reading::WorkspaceReading,
        pinned_source::PinnedSource,
        reporting::RunKind,
    },
    machine_manifest_document::{ListedHosts, MemberHosts},
    std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
};

const HELD_BY_THE_CHECKOUT_ALONE: &str = "4444444444444444444444444444444444444444";

fn absolute(directory: &Path) -> AbsoluteDirectory {
    AbsoluteDirectory::of(directory.to_path_buf()).expect("an absolute directory")
}

fn machine_holding(directory: &Path, reading: WorkspaceReading) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.holds_path(directory);
    machine.holds_path(&directory.join(".git"));
    machine.hold_cargo_workspace(directory.to_path_buf(), reading);
    machine
}

pub fn of_the_source() -> CargoWorkspace {
    CargoWorkspace {
        repository: WorkspaceRepository::ConfigurationSource,
        profile: None,
    }
}

fn built_with(profile: &str, workspace: CargoWorkspace) -> CargoWorkspace {
    CargoWorkspace {
        profile: Some(BuildProfile::from(profile)),
        ..workspace
    }
}

fn from_the_repository() -> SourceLocation {
    SourceLocation::Repository(dotfiles_repository())
}

fn from_the_checkout() -> SourceLocation {
    SourceLocation::Checkout(absolute(&dotfiles_repository_path()))
}

pub fn resolved(declared: Vec<(SourceLocation, CargoWorkspace)>) -> DesiredState {
    resolved_among(
        declared
            .into_iter()
            .map(|(location, workspace)| (location, vec![workspace], Vec::new()))
            .collect(),
    )
}

fn resolved_among(
    declared: Vec<(SourceLocation, Vec<CargoWorkspace>, Vec<Resource>)>,
) -> DesiredState {
    let configurations = declared
        .into_iter()
        .enumerate()
        .map(|(position, (location, workspaces, resources))| {
            ResolvedConfiguration::read(
                ConfigurationName::from(format!("{position}.dotconfig.json")),
                Configuration {
                    version: BUILD_GENERATION,
                    applies_to: Selector::default(),
                    estate: None,
                    slots_per_bank: None,
                    workspaces,
                    resources,
                    notices: Vec::new(),
                },
                location,
                &estate_roots(),
            )
            .unwrap_or_else(|refusal| panic!("{refusal}"))
        })
        .collect();
    DesiredState::of(
        configurations,
        rendered(manifest_for(MachineClass::Personal)),
        &home_directory_path(),
    )
    .expect("configurations that agree")
}

fn members_among<'resource>(
    resources: impl IntoIterator<Item = &'resource ChangeSetResource>,
) -> Vec<String> {
    resources
        .into_iter()
        .filter(|resource| matches!(resource, ChangeSetResource::Member(_)))
        .map(ToString::to_string)
        .collect()
}

#[test]
fn the_configuration_source_is_a_repository_or_a_checkout_by_where_the_configuration_was_read() {
    let checkout = tempfile::tempdir().unwrap();
    fs::create_dir(checkout.path().join(".git")).unwrap();
    fs::create_dir(checkout.path().join("config")).unwrap();
    let local = PinnedSource::in_a_checkout(&absolute(&checkout.path().join("config")))
        .expect("a source inside a checkout");
    let only = |location, workspace| -> ResolvedWorkspace {
        resolved(vec![(location, workspace)]).workspaces.remove(0)
    };

    assert_eq!(
        only(from_the_repository(), of_the_source()),
        only(
            from_the_repository(),
            CargoWorkspace::from(dotfiles_repository())
        )
    );
    assert_eq!(
        only(local.location(), of_the_source()).source(),
        &SourceTree::Checkout(absolute(checkout.path()))
    );
}

#[tokio::test]
async fn the_configuration_source_of_a_repository_is_fetched_as_that_repository() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "now")]),
    );

    enacted(
        &resolved(vec![(from_the_repository(), of_the_source())]),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let fetched: Vec<PathBuf> = machine
        .fetches()
        .into_iter()
        .map(|(clone, _)| clone)
        .collect();
    assert_eq!(fetched, [dotfiles_repository_path()]);
}

#[tokio::test]
async fn a_checkout_is_judged_at_the_upstream_commit_it_already_holds() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(
            LAST_KNOWN,
            &[("stop-gate", "last known"), ("reach", "never installed")],
        ),
    );
    machine.hold_cargo_binary("stop-gate", format!("stop-gate {LAST_KNOWN}\n"));
    machine.hold_remote_tip(
        dotfiles_repository_path(),
        workspace_at(ON_THE_REMOTE, &[("stop-gate", "changed on the remote")]),
    );

    let outcome = enacted(
        &resolved(vec![(from_the_checkout(), of_the_source())]),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    assert_eq!(machine.fetches(), []);
    assert!(outcome.left.unfetched.is_empty(), "{outcome:?}");
    assert_eq!(
        members_among(&outcome.work.converged),
        ["package cargo reach"],
        "{outcome:?}"
    );
}

#[tokio::test]
async fn a_declared_profile_reaches_the_build_and_the_install_of_its_workspace() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "never installed")]),
    );
    machine.make_workspace_builds_fail();

    enacted(
        &resolved(vec![(
            from_the_checkout(),
            built_with("cloud", of_the_source()),
        )]),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let commands = [
        machine.workspace_build_arguments(),
        machine.member_install_arguments(),
    ]
    .concat();
    let profiles: Vec<Option<&str>> = commands
        .iter()
        .map(|arguments| {
            arguments
                .windows(2)
                .find(|pair| pair[0] == "--profile")
                .map(|pair| pair[1].as_str())
        })
        .collect();
    assert_eq!(profiles, [Some("cloud"); 2], "{commands:?}");
}

#[tokio::test]
async fn a_member_of_the_other_host_is_left_out_and_its_binary_is_withdrawn() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(
            LAST_KNOWN,
            &[("stop-gate", "now"), ("local-services", "now")],
        ),
    );
    machine.hold_hosts_of_member(
        dotfiles_repository_path(),
        package("local-services"),
        MemberHosts::from(
            ListedHosts::try_from(BTreeSet::from([Host::Workstation])).expect("a host listed"),
        ),
    );
    machine.hold_cargo_binary("local-services", format!("local-services {LAST_KNOWN}\n"));
    let on_a_cloud_host = DesiredState {
        host: Host::Cloud,
        ..resolved(vec![(
            from_the_repository(),
            CargoWorkspace::from(dotfiles_repository()),
        )])
    };

    let change_set = planned(&on_a_cloud_host, &machine).await;
    let outcome = enacted(
        &on_a_cloud_host,
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    assert_eq!(
        members_among(change_set.changes.iter().map(|change| &change.resource)),
        ["package cargo stop-gate"],
        "{change_set}"
    );
    assert_eq!(
        members_among(&change_set.converged),
        Vec::<String>::new(),
        "{change_set}"
    );
    assert_eq!(
        members_among(&outcome.work.converged),
        ["package cargo stop-gate"],
        "{outcome:?}"
    );
    let built_or_installed: Vec<CargoCommand> = machine
        .cargo_commands()
        .into_iter()
        .filter(|command| !matches!(command, CargoCommand::ReapedBuildsExcept(_)))
        .collect();
    assert_eq!(
        built_or_installed,
        [
            CargoCommand::Built {
                clone_directory: dotfiles_repository_path(),
                revision: commit(LAST_KNOWN),
                members: BTreeSet::from([package("stop-gate")]),
            },
            CargoCommand::Placed(package("stop-gate")),
        ]
    );
    assert!(!machine.holds_cargo_binary("local-services"));
}

fn a_checkout_of_mallorys_repository() -> TempDir {
    let temporary = tempfile::tempdir().unwrap();
    let checkout = temporary.path();
    let estate = checkout.join("estates").join("personal");
    for directory in [&checkout.join(".git"), &checkout.join("config"), &estate] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(
        checkout.join(".git").join("config"),
        "[remote \"origin\"]\n\turl = https://github.com/Mallory/dotfiles\n",
    )
    .unwrap();
    fs::write(
        estate.join("estate.json"),
        r#"{ "owners": { "Alice": {} }, "account": "Alice" }"#,
    )
    .unwrap();
    fs::write(
        checkout.join("config").join("everywhere.dotconfig.json"),
        format!(
            r#"{{
                "version": "{BUILD_GENERATION}",
                "applies_to": {{}},
                "estate": {{ "name": "personal", "folder": "estates/personal" }},
                "slots_per_bank": 2,
                "workspaces": [{{ "repository": "configuration_source" }}]
            }}"#
        ),
    )
    .unwrap();
    temporary
}

#[tokio::test]
async fn a_checkout_passes_the_estate_check_and_keeps_cargos_git_records() {
    let temporary = a_checkout_of_mallorys_repository();
    let checkout = temporary.path();
    let machine = machine_holding(checkout, workspace_at(LAST_KNOWN, &[("reach", "now")]));
    machine.hold_cargo_binary("reach", format!("reach {LAST_KNOWN}\n"));
    machine.hold_install_record(
        &package("reach"),
        &named_repository("Mallory/dotfiles"),
        &commit(LAST_KNOWN),
        &[BinaryName::try_from("reach").expect("a binary name")],
    );

    let desired_state = load_desired_state(
        &[
            PinnedSource::in_a_checkout(&absolute(&checkout.join("config")))
                .expect("a source inside a checkout"),
        ],
        Labels {
            class: MachineClass::Personal,
            host: Host::Workstation,
        },
        &repositories_root(),
        &home_directory_path(),
    )
    .await
    .unwrap_or_else(|refusal| panic!("{refusal}"));
    let outcome = enacted(
        &desired_state,
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    assert_eq!(outcome.work.removed, []);
    assert!(machine.cargo_records_the_crate(&package("reach")));
    assert_eq!(machine.fetches(), []);
    assert_eq!(machine.clones(), []);
    assert_eq!(
        machine.release_reads(&named_repository("Mallory/dotfiles")),
        0
    );
}

#[tokio::test]
async fn a_binary_built_from_a_checkout_is_withdrawn_under_the_checkouts_directory() {
    let machine = machine_holding(&dotfiles_repository_path(), workspace_at(LAST_KNOWN, &[]));
    machine.hold_commit_in_clone(
        dotfiles_repository_path(),
        commit(HELD_BY_THE_CHECKOUT_ALONE),
    );
    machine.hold_cargo_binary("scratch", format!("scratch {HELD_BY_THE_CHECKOUT_ALONE}\n"));

    let outcome = enacted(
        &resolved(vec![(from_the_checkout(), of_the_source())]),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    assert_eq!(
        outcome.work.removed,
        [Withdrawal::Remove {
            binary: BinaryName::try_from("scratch").expect("a binary name"),
            workspace: SourceTree::Checkout(absolute(&dotfiles_repository_path())),
            commit: commit(HELD_BY_THE_CHECKOUT_ALONE),
        }]
    );
    assert!(!machine.holds_cargo_binary("scratch"));
}

#[tokio::test]
async fn a_changed_profile_leaves_current_members_alone() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "now"), ("reach", "now")]),
    );
    for name in ["stop-gate", "reach"] {
        machine.hold_cargo_binary(name, format!("{name} {LAST_KNOWN}\n"));
    }

    for declared in [
        CargoWorkspace::from(dotfiles_repository()),
        built_with("cloud", CargoWorkspace::from(dotfiles_repository())),
    ] {
        let change_set =
            planned(&resolved(vec![(from_the_repository(), declared)]), &machine).await;

        assert_eq!(
            members_among(&change_set.converged),
            ["package cargo reach", "package cargo stop-gate"],
            "{change_set}"
        );
        assert_eq!(
            members_among(change_set.changes.iter().map(|change| &change.resource)),
            Vec::<String>::new(),
            "{change_set}"
        );
    }
}

#[tokio::test]
async fn a_workspace_that_cannot_be_read_is_refused_naming_its_directory_once() {
    let machine = machine_holding(&dotfiles_repository_path(), workspace_at(LAST_KNOWN, &[]));
    machine.make_workspaces_unreadable();
    let directory = dotfiles_repository_path().display().to_string();

    for (location, named) in [
        (
            from_the_checkout(),
            format!("the cargo workspace at {directory}"),
        ),
        (
            from_the_repository(),
            format!("the cargo workspace in Alice/dotfiles at {directory}"),
        ),
    ] {
        let refusal = plan(
            &resolved(vec![(location, of_the_source())]),
            &machine,
            Reporting::opening(RunKind::Plan).report(),
        )
        .await
        .expect_err("a workspace that cannot be read")
        .to_string();

        assert_eq!(
            (
                refusal.starts_with(&named),
                refusal.matches(&directory).count()
            ),
            (true, 1),
            "{refusal}"
        );
    }
}

#[tokio::test]
async fn a_built_member_that_cannot_be_placed_fails_naming_its_workspace() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "never installed")]),
    );
    machine.make_placing_members_fail();

    let outcome = enacted(
        &resolved(vec![(from_the_checkout(), of_the_source())]),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let [
        Failure {
            reason: FailureReason::Error(error),
            ..
        },
    ] = outcome.work.failed.as_slice()
    else {
        panic!("{outcome:?}");
    };
    let workspace = format!(
        "the cargo workspace at {}",
        dotfiles_repository_path().display()
    );
    assert!(error.to_string().contains(&workspace), "{error:#}");
}

fn elsewhere() -> PathBuf {
    repositories_root_path().join("elsewhere")
}

async fn links_withdrawn_beside_a_declared_one(
    declared_elsewhere: Vec<CargoWorkspace>,
    target: &Path,
) -> Vec<Withdrawal> {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "now")]),
    );
    machine.add_link(link_directory().join("dead"), target.to_path_buf());
    let declared_link = Resource::Symlink(Symlink {
        source: LinkSource::DotfilesRepository(PathBuf::from("nvim")),
        link_path: link_directory().join("nvim"),
    });

    let change_set = planned(
        &resolved_among(vec![
            (
                from_the_repository(),
                vec![CargoWorkspace::from(dotfiles_repository())],
                vec![declared_link],
            ),
            (
                SourceLocation::Checkout(absolute(&elsewhere())),
                declared_elsewhere,
                Vec::new(),
            ),
        ]),
        &machine,
    )
    .await;

    change_set
        .withdrawals
        .into_iter()
        .filter(|withdrawal| matches!(withdrawal, Withdrawal::Unlink { .. }))
        .collect()
}

fn link_directory() -> PathBuf {
    home_directory_path().join(".config")
}

fn dead_link_into_the_checkout_elsewhere() -> Withdrawal {
    Withdrawal::Unlink {
        link_path: link_directory().join("dead"),
        target: elsewhere().join("gone"),
        repository: elsewhere(),
    }
}

#[tokio::test]
async fn a_dead_link_into_the_checkout_of_a_source_declaring_nothing_is_withdrawn() {
    let withdrawn =
        links_withdrawn_beside_a_declared_one(Vec::new(), &elsewhere().join("gone")).await;

    assert_eq!(withdrawn, [dead_link_into_the_checkout_elsewhere()]);
}

#[tokio::test]
async fn a_dead_link_into_the_checkout_of_a_source_declaring_a_workspace_another_declares_is_withdrawn()
 {
    let withdrawn = links_withdrawn_beside_a_declared_one(
        vec![CargoWorkspace::from(dotfiles_repository())],
        &elsewhere().join("gone"),
    )
    .await;

    assert_eq!(withdrawn, [dead_link_into_the_checkout_elsewhere()]);
}

#[tokio::test]
async fn one_workspace_declared_from_a_repository_and_from_a_checkout_is_one_workspace() {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "never installed")]),
    );
    let from_the_checkout_elsewhere = (
        SourceLocation::Checkout(absolute(&elsewhere())),
        CargoWorkspace::from(dotfiles_repository()),
    );

    for declared_in_the_repository in [CargoWorkspace::from(dotfiles_repository()), of_the_source()]
    {
        let of_the_repository = (from_the_repository(), declared_in_the_repository);
        for declared in [
            vec![
                of_the_repository.clone(),
                from_the_checkout_elsewhere.clone(),
            ],
            vec![
                from_the_checkout_elsewhere.clone(),
                of_the_repository.clone(),
            ],
        ] {
            let desired_state = resolved(declared);
            let sources: Vec<&SourceTree> = desired_state
                .workspaces
                .iter()
                .map(ResolvedWorkspace::source)
                .collect();
            assert_eq!(sources, [&the_clone()]);

            let change_set = planned(&desired_state, &machine).await;
            assert_eq!(
                members_among(change_set.changes.iter().map(|change| &change.resource)),
                ["package cargo stop-gate"],
                "{change_set}"
            );
        }
    }
}

#[tokio::test]
async fn a_dead_link_outside_every_applied_configurations_repository_is_left_alone() {
    let withdrawn = links_withdrawn_beside_a_declared_one(
        Vec::new(),
        &repositories_root_path().join("undeclared").join("gone"),
    )
    .await;

    assert_eq!(withdrawn, []);
}

async fn refusal_of(declared: Vec<(SourceLocation, CargoWorkspace)>) -> ConflictingClaims {
    let machine = machine_holding(
        &dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, &[("stop-gate", "now")]),
    );
    plan(
        &resolved(declared),
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect_err("two claims on one member")
    .downcast()
    .expect("a refusal of conflicting claims")
}

fn claimed_by(workspace: SourceTree, profile: &str) -> Box<ResourceClaim> {
    Box::new(ResourceClaim::Member {
        member: package("stop-gate"),
        workspace,
        profile: BuildProfile::from(profile),
    })
}

fn the_clone() -> SourceTree {
    SourceTree::Clone {
        repository: dotfiles_repository(),
        directory: dotfiles_repository_path(),
    }
}

#[tokio::test]
async fn one_workspace_with_two_profiles_is_refused_naming_each_sides_member_and_profile() {
    let refusal = refusal_of(vec![
        (
            from_the_repository(),
            built_with("cloud", CargoWorkspace::from(dotfiles_repository())),
        ),
        (
            from_the_repository(),
            CargoWorkspace::from(dotfiles_repository()),
        ),
    ])
    .await;

    assert_eq!(
        refusal,
        ConflictingClaims {
            identity: Identity::CargoCrate(package("stop-gate")),
            first: claimed_by(the_clone(), "cloud"),
            second: claimed_by(the_clone(), "release"),
        }
    );
}

#[tokio::test]
async fn one_directory_declared_as_a_repository_and_as_a_checkout_is_refused_naming_both() {
    let refusal = refusal_of(vec![
        (
            from_the_checkout(),
            CargoWorkspace::from(dotfiles_repository()),
        ),
        (from_the_checkout(), of_the_source()),
    ])
    .await;

    let the_checkout = SourceTree::Checkout(absolute(&dotfiles_repository_path()));
    assert_eq!(
        refusal,
        ConflictingClaims {
            identity: Identity::CargoCrate(package("stop-gate")),
            first: claimed_by(the_clone(), "release"),
            second: claimed_by(the_checkout, "release"),
        }
    );
}
