#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use {
    declarations::{Reporting, declaring, dotfiles_repository, enacted},
    dotfiles_configurator::{
        configuration::{BinaryName, CargoWorkspace, CrateName, Notice},
        convergence::ApplyOutcome,
        machine::{
            ReadMachine, superseded_name,
            workspace_reading::{
                Fingerprint, MemberReading, ObjectHash, Revision, WorkspaceReading,
            },
        },
        reporting::RunKind,
    },
    fake_machine::{FakeMachine, dotfiles_repository_path},
    proptest::prelude::*,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
    },
};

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

fn content_held_now() -> Fingerprint {
    Fingerprint {
        crate_subtree: ObjectHash::from("what the workspace holds now"),
        workspace_bindings: BTreeMap::new(),
        lock_closure: ObjectHash::from("the lock closure"),
        dependency_subtrees: BTreeMap::new(),
    }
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
            revision: Revision::from(revision),
            members: members
                .keys()
                .map(|name| {
                    (
                        CrateName::from(name.as_str()),
                        MemberReading {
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
