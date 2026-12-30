use {
    crate::{
        declarations::{Reporting, read_from_alice_and_her_employer},
        fake_machine::FakeMachine,
    },
    dotfiles_configurator::{
        configuration::{Candidates, Command, PresenceCheck, Resource, ResourceKind, Shell},
        convergence::{ChangeSet, plan},
        desired_state::ChangeSetResource,
        machine::ReadMachine,
        reporting::RunKind,
    },
    std::path::PathBuf,
};

const COMPLETIONS: &str = ".completions";

fn command(argument: &str, presence_check: Option<PresenceCheck>) -> Resource {
    Resource::Command(Command {
        shell: Shell::Bash,
        args: vec![argument.to_owned()],
        presence_check,
    })
}

fn completions_exist() -> PresenceCheck {
    PresenceCheck::PathExists {
        paths: Candidates::try_from(vec![PathBuf::from(COMPLETIONS)]).expect("one candidate"),
    }
}

async fn planned(machine: &FakeMachine, alices: Resource, employers: Resource) -> ChangeSet {
    let (change_set, _) = plan(
        &read_from_alice_and_her_employer(vec![alices], vec![employers]),
        machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect("a plan");
    change_set
}

fn commands_among<'listed>(
    resources: impl IntoIterator<Item = &'listed ChangeSetResource>,
) -> Vec<String> {
    resources
        .into_iter()
        .filter(|resource| resource.kind() == ResourceKind::Command)
        .map(ChangeSetResource::name)
        .collect()
}

fn commands_to_run(change_set: &ChangeSet) -> Vec<String> {
    commands_among(change_set.changes.iter().map(|change| &change.resource))
}

#[tokio::test]
async fn a_command_two_configurations_declare_is_listed_once() {
    let change_set = planned(
        &FakeMachine::default(),
        command("refresh-completions", None),
        command("refresh-completions", None),
    )
    .await;

    assert_eq!(
        commands_to_run(&change_set),
        vec![command("refresh-completions", None).name()]
    );
}

#[tokio::test]
async fn two_commands_doing_different_work_are_both_listed() {
    let change_set = planned(
        &FakeMachine::default(),
        command("refresh-completions", None),
        command("sync-secrets", None),
    )
    .await;

    assert_eq!(
        commands_to_run(&change_set),
        vec![
            command("refresh-completions", None).name(),
            command("sync-secrets", None).name(),
        ]
    );
}

#[tokio::test]
async fn a_command_two_configurations_find_already_done_is_counted_once() {
    let machine = FakeMachine::default();
    machine.holds_path(&machine.home_directory().join(COMPLETIONS));
    let refreshing = command("refresh-completions", Some(completions_exist()));

    let change_set = planned(&machine, refreshing.clone(), refreshing.clone()).await;

    assert_eq!(
        commands_among(&change_set.converged),
        vec![refreshing.name()]
    );
}

#[tokio::test]
async fn a_command_already_done_for_one_configuration_is_still_listed_for_the_other() {
    let machine = FakeMachine::default();
    machine.holds_path(&machine.home_directory().join(COMPLETIONS));
    let unconditional = command("refresh-completions", None);

    let change_set = planned(
        &machine,
        command("refresh-completions", Some(completions_exist())),
        unconditional.clone(),
    )
    .await;

    assert_eq!(commands_to_run(&change_set), vec![unconditional.name()]);
}
