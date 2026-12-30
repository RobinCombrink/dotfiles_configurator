use {super::*, proptest::prelude::*};

#[test]
fn a_plan_exits_zero_on_a_converged_machine_and_one_on_any_other() {
    assert_eq!(Convergence::Converged.status(), 0);
    assert_eq!(Convergence::Unconverged.status(), 1);
}

#[test]
fn an_apply_that_reached_its_end_exits_as_a_plan_of_the_machine_it_leaves_would() {
    assert_eq!(ApplyEnding::Reached(Convergence::Converged).status(), 0);
    assert_eq!(ApplyEnding::Reached(Convergence::Unconverged).status(), 1);
}

#[test]
fn an_apply_that_changed_nothing_exits_as_neither_converged_nor_failed() {
    assert_eq!(ApplyEnding::DidNothing.status(), 2);
}

#[test]
fn an_elevated_batch_that_wrote_its_results_exits_zero() {
    assert_eq!(ResultsWritten.status(), 0);
}

proptest! {
    #[test]
    fn an_apply_that_handed_its_run_over_exits_with_whatever_its_successor_did(
        status in any::<i32>(),
    ) {
        prop_assert_eq!(ApplyEnding::HandedOver(Successor { status }).status(), status);
    }
}
