use {
    crate::{
        declarations::{Reporting, declaring, enacted, named_repository},
        fake_machine::{Checkout, FakeMachine, TipStanding, repositories_root_path},
    },
    dotfiles_configurator::{
        configuration::{CloneDepth, Resource},
        convergence::plan,
        ending::Convergence,
        reporting::RunKind,
    },
    std::{num::NonZeroU32, path::PathBuf},
};

const FLUTTER: &str = "flutter/flutter";

fn clone_of_flutter() -> PathBuf {
    repositories_root_path().join("personal").join("flutter")
}

fn on_a_branch_of_alices_behind_its_remote() -> Checkout {
    Checkout {
        branch: "a-branch-of-alices".to_owned(),
        standing: TipStanding::BehindTheTip,
    }
}

#[tokio::test]
async fn a_clone_on_a_persons_own_branch_behind_its_remote_is_left_there_and_not_reported() {
    let machine = FakeMachine::default();
    machine.hold_clone_with(
        &clone_of_flutter(),
        on_a_branch_of_alices_behind_its_remote(),
    );
    let desired_state = declaring(
        vec![Resource::Repository(named_repository(FLUTTER).into())],
        Vec::new(),
    );
    let before = machine.fingerprint();

    let planning = Reporting::opening(RunKind::Plan);
    let (change_set, _) = plan(&desired_state, &machine, planning.report())
        .await
        .expect("a plan");
    assert!(change_set.is_converged(), "{change_set:?}");
    assert!(change_set.found.is_empty(), "{:?}", change_set.found);

    let applying = Reporting::opening(RunKind::Apply);
    let outcome = enacted(&desired_state, &machine, &applying).await;

    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    assert!(!applying.shown().contains(FLUTTER), "{}", applying.shown());
    assert_eq!(
        machine.checked_out_in(&clone_of_flutter()),
        Some(on_a_branch_of_alices_behind_its_remote())
    );
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn deepening_a_shallow_clone_leaves_a_persons_own_branch_where_it_was() {
    let machine = FakeMachine::default();
    machine.hold_shallow_clone(&clone_of_flutter(), CloneDepth::from(NonZeroU32::MIN));
    machine.hold_clone_with(
        &clone_of_flutter(),
        on_a_branch_of_alices_behind_its_remote(),
    );

    let applying = Reporting::opening(RunKind::Apply);
    let outcome = enacted(
        &declaring(
            vec![Resource::Repository(named_repository(FLUTTER).into())],
            Vec::new(),
        ),
        &machine,
        &applying,
    )
    .await;

    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    assert_eq!(machine.shallow_clone_depth(&clone_of_flutter()), None);
    assert_eq!(
        machine.checked_out_in(&clone_of_flutter()),
        Some(on_a_branch_of_alices_behind_its_remote())
    );
}
