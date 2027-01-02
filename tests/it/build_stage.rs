use {
    crate::{
        declarations::{
            Reporting, WORKSPACE_REVISION, commit, content_held_now, declaring,
            dotfiles_repository, enacted, named_repository,
        },
        fake_machine::{CargoCommand, FakeMachine, dotfiles_repository_path},
    },
    configuration::{
        BinaryName, CargoPackage, CargoSource, CargoWorkspace, Package, PackageCurrency,
        PackageName, Resource, WingetPackage,
    },
    dotfiles_configurator::{
        convergence::ApplyOutcome,
        machine::ReadMachine,
        machine::build_cache::{CloneName, KeptBuilds},
        machine::workspace_reading::{MemberReading, WorkspaceReading},
        reporting::{EntryStatus, RunKind},
    },
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Installed {
    Never,
    FromWhatTheWorkspaceHoldsNow,
}

fn never_installed() -> Installed {
    Installed::Never
}

fn installed_from_what_the_workspace_holds_now() -> Installed {
    Installed::FromWhatTheWorkspaceHoldsNow
}

fn machine_holding_the_workspace(members: &[(&str, Installed)]) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    machine.hold_cargo_workspace(
        dotfiles_repository_path(),
        WorkspaceReading {
            revision: commit(WORKSPACE_REVISION),
            members: members
                .iter()
                .map(|(name, _)| {
                    (
                        PackageName::try_from(*name).expect("a package name"),
                        MemberReading {
                            directory: Path::new("tools").join(name),
                            desired: content_held_now(),
                            binaries: BTreeSet::from([
                                BinaryName::try_from(*name).expect("a binary name")
                            ]),
                        },
                    )
                })
                .collect(),
        },
    );
    for (name, installed) in members {
        if *installed == Installed::FromWhatTheWorkspaceHoldsNow {
            machine.hold_cargo_binary(name, format!("{name} {WORKSPACE_REVISION}\n"));
        }
    }
    machine
}

async fn applying(resources: Vec<Resource>, machine: &FakeMachine) -> ApplyOutcome {
    applying_reported_to(resources, machine, &Reporting::opening(RunKind::Apply)).await
}

async fn applying_reported_to(
    resources: Vec<Resource>,
    machine: &FakeMachine,
    reporting: &Reporting,
) -> ApplyOutcome {
    let desired_state = declaring(resources, vec![CargoWorkspace::from(dotfiles_repository())]);

    enacted(&desired_state, machine, reporting).await
}

fn built(members: &[&str]) -> CargoCommand {
    CargoCommand::Built {
        clone_directory: dotfiles_repository_path(),
        revision: commit(WORKSPACE_REVISION),
        members: members
            .iter()
            .map(|name| PackageName::try_from(*name).expect("a package name"))
            .collect(),
    }
}

fn installed(crate_name: &str) -> CargoCommand {
    CargoCommand::Installed(PackageName::try_from(crate_name).expect("a package name"))
}

fn placed(crate_name: &str) -> CargoCommand {
    CargoCommand::Placed(PackageName::try_from(crate_name).expect("a package name"))
}

fn builds_and_installs(machine: &FakeMachine) -> Vec<CargoCommand> {
    machine
        .cargo_commands()
        .into_iter()
        .filter(|command| !matches!(command, CargoCommand::ReapedBuildsExcept(_)))
        .collect()
}

#[tokio::test]
async fn the_changed_members_of_a_workspace_build_once_and_are_placed_with_no_cargo_install() {
    let machine = machine_holding_the_workspace(&[
        ("claude-session", never_installed()),
        ("stop-gate", installed_from_what_the_workspace_holds_now()),
        ("session-mining", never_installed()),
    ]);

    applying(Vec::new(), &machine).await;

    assert_eq!(
        builds_and_installs(&machine),
        vec![
            built(&["claude-session", "session-mining"]),
            placed("claude-session"),
            placed("session-mining"),
        ]
    );
    assert_eq!(machine.cargo_installs(), 0);
}

#[tokio::test]
async fn a_member_the_build_did_not_produce_installs_while_the_others_are_placed() {
    let machine = machine_holding_the_workspace(&[
        ("claude-session", never_installed()),
        ("session-mining", never_installed()),
    ]);
    machine.make_member_fail_to_build("claude-session");

    let outcome = applying(Vec::new(), &machine).await;

    assert_eq!(
        builds_and_installs(&machine),
        vec![
            built(&["claude-session", "session-mining"]),
            installed("claude-session"),
            placed("session-mining"),
        ]
    );
    assert_eq!(outcome.work.converged.len(), 2, "{outcome:?}");
}

#[tokio::test]
async fn the_build_cache_is_reaped_once_before_the_stage_rather_than_per_install() {
    let machine = machine_holding_the_workspace(&[
        ("claude-session", never_installed()),
        ("session-mining", never_installed()),
    ]);

    applying(Vec::new(), &machine).await;

    let commands = machine.cargo_commands();
    let reaped: Vec<&CargoCommand> = commands
        .iter()
        .filter(|command| matches!(command, CargoCommand::ReapedBuildsExcept(_)))
        .collect();
    assert_eq!(reaped.len(), 1, "{commands:?}");
    assert_eq!(commands.first(), reaped.first().copied());
}

#[tokio::test]
async fn reaping_keeps_every_declared_repository_whether_or_not_this_apply_builds_it() {
    let machine = machine_holding_the_workspace(&[("session-mining", never_installed())]);
    let undrifted = CargoWorkspace::from(named_repository("Alice/tools"));
    let desired_state = declaring(
        Vec::new(),
        vec![CargoWorkspace::from(dotfiles_repository()), undrifted],
    );

    enacted(
        &desired_state,
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let named = |name: &str| CloneName::of(Path::new(name)).expect("a name");
    assert_eq!(
        machine.cargo_commands().first(),
        Some(&CargoCommand::ReapedBuildsExcept(KeptBuilds {
            declared: BTreeSet::from([named("dotfiles"), named("tools")]),
        }))
    );
}

#[tokio::test]
async fn a_crate_from_outside_any_workspace_installs_with_no_build_or_reaping_before_it() {
    let machine = machine_holding_the_workspace(&[(
        "stop-gate",
        installed_from_what_the_workspace_holds_now(),
    )]);
    let ripgrep = Resource::Package(Package::Cargo(CargoPackage {
        crate_name: PackageName::try_from("ripgrep").expect("a package name"),
        source: CargoSource::Registry {
            version: PackageCurrency::Latest,
        },
    }));

    applying(vec![ripgrep], &machine).await;

    assert_eq!(machine.cargo_commands(), vec![installed("ripgrep")]);
}

#[tokio::test]
async fn a_held_resource_is_reported_as_held_once() {
    let machine = machine_holding_the_workspace(&[("session-mining", never_installed())]);
    machine.execute_binary_that_cannot_be_displaced("session-mining");
    let powershell = Resource::Package(Package::Winget(WingetPackage {
        id: "Microsoft.PowerShell".into(),
        version: PackageCurrency::Latest,
    }));

    let outcome = applying(vec![powershell], &machine).await;

    assert!(outcome.work.passes > 1, "{outcome:?}");
    let held: Vec<String> = outcome
        .work
        .held
        .iter()
        .map(|held| held.resource.name())
        .collect();
    assert_eq!(held, ["session-mining"]);
}

fn root_named_by(arguments: &[String]) -> Option<PathBuf> {
    arguments
        .iter()
        .position(|argument| argument == "--root")
        .and_then(|position| arguments.get(position + 1))
        .map(PathBuf::from)
}

#[tokio::test]
async fn a_member_install_runs_cargo_untracked_into_staging_and_never_where_cargo_installs() {
    let machine = machine_holding_the_workspace(&[
        ("claude-session", never_installed()),
        ("session-mining", never_installed()),
    ]);
    machine.make_workspace_builds_fail();

    applying(Vec::new(), &machine).await;

    let installs = machine.member_install_arguments();
    let cargo_home = machine
        .cargo_binaries_directory()
        .parent()
        .map(Path::to_path_buf);
    assert_eq!(installs.len(), 2, "{installs:?}");
    for arguments in &installs {
        let root = root_named_by(arguments);
        assert!(
            arguments.contains(&"--no-track".to_owned())
                && root.as_ref().is_some_and(|root| {
                    root.starts_with(machine.build_cache_directory())
                        && Some(root) != cargo_home.as_ref()
                }),
            "{arguments:?}"
        );
    }
    assert_eq!(machine.displacing_installs(), 0);
}

#[tokio::test]
async fn a_crate_from_the_registry_still_installs_where_cargo_installs() {
    let machine = machine_holding_the_workspace(&[]);
    let ripgrep = Resource::Package(Package::Cargo(CargoPackage {
        crate_name: PackageName::try_from("ripgrep").expect("a package name"),
        source: CargoSource::Registry {
            version: PackageCurrency::Latest,
        },
    }));

    applying(vec![ripgrep], &machine).await;

    assert_eq!(
        (
            machine.displacing_installs(),
            machine.member_install_arguments().len()
        ),
        (1, 0)
    );
}

#[tokio::test]
async fn a_build_that_fails_leaves_each_member_to_build_in_its_own_install() {
    let machine = machine_holding_the_workspace(&[
        ("claude-session", never_installed()),
        ("session-mining", never_installed()),
    ]);
    machine.make_workspace_builds_fail();

    let outcome = applying(Vec::new(), &machine).await;

    assert!(outcome.work.failed.is_empty(), "{outcome:?}");
    assert_eq!(outcome.work.converged.len(), 2, "{outcome:?}");
}

fn states_of_the_build_and_of_its_one_member(reporting: &Reporting) -> [Vec<EntryStatus>; 2] {
    let states: Vec<Vec<EntryStatus>> = reporting
        .states_by_entry()
        .into_iter()
        .map(|(_, states)| states)
        .collect();
    states
        .try_into()
        .expect("a build and its one member, each an entry of its own")
}

#[tokio::test]
async fn a_workspace_build_is_reported_in_its_own_entry_from_running_to_converged() {
    let machine = machine_holding_the_workspace(&[("claude-session", never_installed())]);
    let reporting = Reporting::opening(RunKind::Apply);

    applying_reported_to(Vec::new(), &machine, &reporting).await;

    let [build, _] = states_of_the_build_and_of_its_one_member(&reporting);
    assert!(
        matches!(
            build[..],
            [EntryStatus::Running { .. }, EntryStatus::Converged { .. }]
        ),
        "{build:?}"
    );
}

#[tokio::test]
async fn a_workspace_build_that_fails_is_reported_failed_in_its_own_entry() {
    let machine = machine_holding_the_workspace(&[("claude-session", never_installed())]);
    machine.make_workspace_builds_fail();
    let reporting = Reporting::opening(RunKind::Apply);

    applying_reported_to(Vec::new(), &machine, &reporting).await;

    let [build, member] = states_of_the_build_and_of_its_one_member(&reporting);
    assert!(
        matches!(
            build[..],
            [EntryStatus::Running { .. }, EntryStatus::Failed]
        ),
        "{build:?}"
    );
    assert!(
        matches!(member.last(), Some(EntryStatus::Converged { .. })),
        "{member:?}"
    );
}
