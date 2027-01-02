use {super::*, proptest::prelude::*};

#[test]
fn a_run_answered_in_advance_is_not_asked_even_where_it_could_have_been() {
    assert_eq!(
        Operator::of(true, Asking::Possible),
        Ok(Operator::AnsweredInAdvance)
    );
}

#[test]
fn a_run_answered_in_advance_proceeds_where_nothing_could_have_been_asked() {
    assert_eq!(
        Operator::of(true, Asking::Impossible),
        Ok(Operator::AnsweredInAdvance)
    );
}

#[test]
fn a_run_that_can_ask_puts_the_question_to_the_person_at_the_terminal() {
    assert_eq!(
        Operator::of(false, Asking::Possible),
        Ok(Operator::AtATerminal)
    );
}

#[test]
fn a_run_that_can_neither_ask_nor_was_answered_in_advance_is_refused() {
    assert_eq!(Operator::of(false, Asking::Impossible), Err(NoOneToAsk));
}

#[test]
fn an_answer_given_in_advance_is_taken_without_reading_the_terminal() {
    assert_eq!(
        Operator::AnsweredInAdvance.confirmation("Enact this change set?"),
        Confirmation::Proceed
    );
}

proptest! {
    #[test]
    fn an_answer_of_anything_but_a_plain_yes_declines(
        answer in prop_oneof![".*", r"\s{0,2}[yY][a-zA-Z]{0,4}\s{0,2}"].prop_filter(
            "a plain yes has a rule of its own",
            |answer| !["y", "yes"].contains(&answer.trim().to_lowercase().as_str()),
        ),
    ) {
        prop_assert_eq!(Confirmation::from(answer.as_str()), Confirmation::Declined);
    }

    #[test]
    fn a_plain_yes_proceeds_however_it_is_capitalised_and_surrounded_by_whitespace(
        answer in r"\s{0,3}([yY]|[yY][eE][sS])\s{0,3}",
    ) {
        prop_assert_eq!(Confirmation::from(answer.as_str()), Confirmation::Proceed);
    }
}
