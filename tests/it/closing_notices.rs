use {
    crate::{
        declarations::{Reporting, content_held_now, declaring, dotfiles_repository, enacted},
        fake_machine::{FakeMachine, dotfiles_repository_path},
    },
    configuration::{
        BinaryName, CargoWorkspace, EnvironmentVariable, Notice, PackageName, Resource, Variable,
        VariableName, VariableValue,
    },
    dotfiles_configurator::{
        confirmation::Operator,
        convergence::{ApplyOutcome, Enactment, WorkDone, apply::apply},
        currency::SelfReplacement,
        machine::{
            ReadMachine, superseded_name,
            workspace_reading::{MemberReading, WorkspaceReading},
        },
        prerequisite::SigningIn,
        reporting::RunKind,
    },
    git_names::Commit,
    proptest::prelude::*,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
    },
};

async fn handed_over_by(machine: &FakeMachine, resources: Vec<Resource>) -> WorkDone {
    let reporting = Reporting::opening(RunKind::Apply);
    let enactment = apply(
        reporting.alone(),
        &declaring(resources, Vec::new()),
        machine,
        reporting.report(),
        &Operator::AnsweredInAdvance,
        &SigningIn::none(),
        &SelfReplacement::Available,
    )
    .await
    .expect("an apply that runs");

    match enactment {
        Enactment::ReplacedItself { work, .. } => *work,
        Enactment::Enacted(_) | Enactment::Declined(_) => panic!("{enactment:?}"),
    }
}

#[tokio::test]
async fn a_run_that_changed_the_environment_says_so_before_a_newer_build_carries_it_on() {
    let editor = VariableName::try_from("EDITOR").expect("a variable name");
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator_once_set(&editor, "10.0.0");

    let work = handed_over_by(
        &machine,
        vec![Resource::EnvironmentVariable(
            EnvironmentVariable::Variable(Variable {
                name: editor,
                value: VariableValue::from("nvim"),
            }),
        )],
    )
    .await;

    assert_eq!(work.notices, vec![Notice::EnvironmentChanged]);
}

#[tokio::test]
async fn a_run_that_left_the_environment_alone_hands_over_without_a_notice() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator("10.0.0");

    let work = handed_over_by(&machine, Vec::new()).await;

    assert_eq!(work.notices, Vec::<Notice>::new());
}

#[derive(Debug, Clone, Copy)]
struct Member {
    installed_by_this_apply: bool,
    executing: bool,
    left_by_an_earlier_run: bool,
}

fn member_strategy() -> impl Strategy<Value = Member> {
    (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
        |(installed_by_this_apply, executing, left_by_an_earlier_run)| Member {
            installed_by_this_apply,
            executing,
            left_by_an_earlier_run,
        },
    )
}

fn revision_strategy() -> impl Strategy<Value = String> {
    "[0-9a-f]{40}"
}

fn binary_path(machine: &FakeMachine, name: &str) -> PathBuf {
    machine
        .cargo_binaries_directory()
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

fn machine_holding(
    members: &BTreeMap<String, Member>,
    revision: &str,
    older_revision: &str,
) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    machine.hold_cargo_workspace(
        dotfiles_repository_path(),
        WorkspaceReading {
            revision: Commit::try_from(revision).expect("a full commit"),
            members: members
                .keys()
                .map(|name| {
                    (
                        PackageName::try_from(name.as_str()).expect("a package name"),
                        MemberReading {
                            directory: std::path::Path::new("tools").join(name),
                            desired: content_held_now(),
                            binaries: BTreeSet::from([
                                BinaryName::try_from(name.as_str()).expect("a binary name")
                            ]),
                        },
                    )
                })
                .collect(),
        },
    );
    for (name, member) in members {
        let installed_from = match member.installed_by_this_apply {
            true => older_revision,
            false => revision,
        };
        machine.hold_cargo_binary(name, format!("{name} {installed_from}\n"));
        if member.left_by_an_earlier_run {
            machine.leave_superseded_image(name);
        }
        if member.executing {
            machine.execute_binary(name);
        }
    }
    machine
}

fn applying(machine: &FakeMachine) -> ApplyOutcome {
    let desired_state = declaring(
        Vec::new(),
        vec![CargoWorkspace {
            repository: dotfiles_repository(),
        }],
    );
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(enacted(
            &desired_state,
            machine,
            &Reporting::opening(RunKind::Apply),
        ))
}

fn superseded_images_named(outcome: &ApplyOutcome) -> Vec<PathBuf> {
    outcome
        .work
        .notices
        .iter()
        .filter_map(|notice| match notice {
            Notice::SupersededImage(path) => Some(path.clone()),
            _ => None,
        })
        .collect()
}

proptest! {
    #[test]
    fn an_apply_closes_on_exactly_the_images_of_running_binaries_it_or_an_earlier_run_replaced(
        members in prop::collection::btree_map("[a-z][a-z0-9]{2,11}", member_strategy(), 0..6),
        revision in revision_strategy(),
        older_revision in revision_strategy(),
    ) {
        prop_assume!(revision != older_revision);
        let machine = machine_holding(&members, &revision, &older_revision);

        let outcome = applying(&machine);

        let mut expected: Vec<PathBuf> = members
            .iter()
            .filter(|(_, member)| {
                member.executing
                    && (member.installed_by_this_apply || member.left_by_an_earlier_run)
            })
            .map(|(name, _)| superseded_name(&binary_path(&machine, name)))
            .collect();
        expected.sort();
        let mut named = superseded_images_named(&outcome);
        named.sort();
        prop_assert_eq!(named, expected);
    }
}
