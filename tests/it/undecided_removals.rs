use {
    crate::{
        declarations::{
            LAST_KNOWN, Reporting, commit, dotfiles_repository, enacted, package, planned,
            read_out_of_the_dotfiles_repository, workspace_at,
        },
        fake_machine::{FakeMachine, dotfiles_repository_path, home_directory_path},
    },
    configuration::{BinaryName, CargoWorkspace, LinkSource, Resource, Symlink},
    dotfiles_configurator::{
        convergence::{ChangeSet, UndecidedRemoval, Withdrawal},
        desired_state::DesiredState,
        ending::Convergence,
        machine::{CommandOutput, Exited, ReadInvocation, ReadMachine},
        reporting::{Remark, RunKind},
    },
    std::path::PathBuf,
};

fn declaring_the_workspace() -> DesiredState {
    read_out_of_the_dotfiles_repository(
        Vec::new(),
        vec![CargoWorkspace::from(dotfiles_repository())],
        Vec::new(),
    )
}

fn machine_holding_an_empty_workspace() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.holds_path(&dotfiles_repository_path());
    machine.holds_path(&dotfiles_repository_path().join(".git"));
    machine.hold_cargo_workspace(dotfiles_repository_path(), workspace_at(LAST_KNOWN, &[]));
    machine
}

async fn converged(desired_state: &DesiredState, machine: FakeMachine) -> FakeMachine {
    let outcome = enacted(desired_state, &machine, &Reporting::opening(RunKind::Apply)).await;
    assert_eq!(outcome.convergence(), Convergence::Converged);
    machine
}

fn undecided_alone_keeping_it_unconverged(change_set: &ChangeSet) -> &[UndecidedRemoval] {
    assert!(!change_set.is_converged(), "{change_set}");
    let decided = ChangeSet {
        undecided: Vec::new(),
        ..change_set.clone()
    };
    assert!(decided.is_converged(), "{change_set}");
    &change_set.undecided
}

#[tokio::test]
async fn cargos_list_that_cannot_be_read_leaves_removals_undecided_and_the_machine_unconverged() {
    let desired_state = declaring_the_workspace();
    let machine = converged(&desired_state, machine_holding_an_empty_workspace()).await;
    machine.make_reading_fail(ReadInvocation::CargoInstalledCrates, "corrupt metadata");

    let change_set = planned(&desired_state, &machine).await;

    let undecided = undecided_alone_keeping_it_unconverged(&change_set);
    assert!(
        matches!(undecided, [UndecidedRemoval::CargoRecordsUnread(_)]),
        "{undecided:?}"
    );
}

#[tokio::test]
async fn cargos_list_holding_a_line_that_names_no_crate_leaves_removals_undecided() {
    let desired_state = declaring_the_workspace();
    let machine = converged(&desired_state, machine_holding_an_empty_workspace()).await;
    machine.answer_reading_with(
        ReadInvocation::CargoInstalledCrates,
        CommandOutput {
            exited: Exited::Code(0),
            standard_output: "no crate is named here\n".to_owned(),
            standard_error: String::new(),
        },
    );

    let change_set = planned(&desired_state, &machine).await;

    let undecided = undecided_alone_keeping_it_unconverged(&change_set);
    assert!(
        matches!(undecided, [UndecidedRemoval::CargoRecordsUnread(_)]),
        "{undecided:?}"
    );
}

#[tokio::test]
async fn a_clone_that_cannot_be_opened_to_look_up_a_binarys_commit_is_named_as_undecided() {
    let desired_state = declaring_the_workspace();
    let machine = converged(&desired_state, machine_holding_an_empty_workspace()).await;
    machine.hold_cargo_binary("scratch", format!("scratch {LAST_KNOWN}\n"));
    machine.make_clone_unopenable(dotfiles_repository_path());

    let change_set = planned(&desired_state, &machine).await;

    let undecided = undecided_alone_keeping_it_unconverged(&change_set);
    assert!(
        matches!(
            undecided,
            [UndecidedRemoval::CloneUnread(unread)] if unread.clone == dotfiles_repository_path()
        ),
        "{undecided:?}"
    );
}

#[tokio::test]
async fn cargos_binaries_that_cannot_be_listed_leave_binaries_undecided_and_its_records_decided() {
    let desired_state = declaring_the_workspace();
    let machine = converged(&desired_state, machine_holding_an_empty_workspace()).await;
    let binaries = machine.cargo_binaries_directory();
    machine.make_directory_unreadable(binaries.clone());
    machine.hold_install_record(
        &package("reach"),
        &dotfiles_repository(),
        &commit(LAST_KNOWN),
        &[BinaryName::try_from("reach").expect("a binary name")],
    );

    let change_set = planned(&desired_state, &machine).await;

    assert!(
        change_set.undecided.iter().any(|undecided| matches!(
            undecided,
            UndecidedRemoval::BinariesUnread(failure) if failure.path == binaries
        )),
        "{change_set}"
    );
    assert!(
        matches!(
            change_set.withdrawals.as_slice(),
            [Withdrawal::Untrack { .. }]
        ),
        "{change_set}"
    );
}

#[tokio::test]
async fn a_directory_of_links_that_cannot_be_listed_leaves_its_dangling_links_undecided() {
    let links = home_directory_path().join(".config");
    let desired_state = read_out_of_the_dotfiles_repository(
        vec![Resource::Symlink(Symlink {
            source: LinkSource::DotfilesRepository(PathBuf::from("nvim")),
            link_path: links.join("nvim"),
        })],
        Vec::new(),
        Vec::new(),
    );
    let machine = machine_holding_an_empty_workspace();
    machine.make_directory_unreadable(links.clone());

    let change_set = planned(&desired_state, &machine).await;

    assert!(
        matches!(
            change_set.undecided.as_slice(),
            [UndecidedRemoval::LinksUnread(failure)] if failure.path == links
        ),
        "{change_set}"
    );
}

#[tokio::test]
async fn a_directory_that_cannot_be_searched_for_superseded_images_leaves_them_undecided() {
    let desired_state = read_out_of_the_dotfiles_repository(Vec::new(), Vec::new(), Vec::new());
    let machine = converged(&desired_state, FakeMachine::default()).await;
    let binaries = machine.binaries_directory();
    machine.make_directory_unreadable(binaries.clone());

    let change_set = planned(&desired_state, &machine).await;

    let undecided = undecided_alone_keeping_it_unconverged(&change_set);
    assert!(
        matches!(
            undecided,
            [UndecidedRemoval::SupersededImagesUnread(failure)] if failure.path == binaries
        ),
        "{undecided:?}"
    );
}

#[tokio::test]
async fn a_configuration_with_no_cargo_work_leaves_no_removal_undecided() {
    let desired_state = read_out_of_the_dotfiles_repository(Vec::new(), Vec::new(), Vec::new());
    let machine = converged(&desired_state, FakeMachine::default()).await;
    machine.make_reading_fail(ReadInvocation::CargoInstalledCrates, "corrupt metadata");

    let change_set = planned(&desired_state, &machine).await;

    assert!(change_set.undecided.is_empty(), "{change_set}");
    assert!(change_set.is_converged(), "{change_set}");
}

#[tokio::test]
async fn an_apply_that_leaves_a_removal_undecided_ends_unconverged_and_says_which() {
    let desired_state = declaring_the_workspace();
    let machine = converged(&desired_state, machine_holding_an_empty_workspace()).await;
    machine.make_reading_fail(ReadInvocation::CargoInstalledCrates, "corrupt metadata");
    let reporting = Reporting::opening(RunKind::Apply);

    let outcome = enacted(&desired_state, &machine, &reporting).await;

    let [undecided] = outcome.left.undecided.as_slice() else {
        panic!("expected one undecided removal, got {outcome:?}");
    };
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
    assert_eq!(
        reporting.remarks(),
        [Remark::Undecided(undecided.to_string())]
    );
}
