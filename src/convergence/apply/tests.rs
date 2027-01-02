use super::*;

fn nothing_left_standing() -> LeftStanding {
    LeftStanding {
        blocked: Vec::new(),
        uncloned: Vec::new(),
        unfetched: Vec::new(),
        unverified: Vec::new(),
        unremoved: Vec::new(),
        undecided: Vec::new(),
    }
}

#[test]
fn a_run_handed_to_a_newer_build_closes_without_a_word_on_what_it_left_standing() {
    assert_eq!(WorkDone::default().closing().left_standing, None);
}

#[test]
fn a_run_that_finished_closes_on_what_it_left_standing_even_where_that_is_nothing() {
    let outcome = ApplyOutcome {
        work: WorkDone::default(),
        left: nothing_left_standing(),
    };

    assert_eq!(
        outcome.closing().left_standing,
        Some(StillStanding::default())
    );
}
