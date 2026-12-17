use super::*;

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

#[test]
fn an_answer_of_something_other_than_yes_declines() {
    assert_eq!(Confirmation::from("maybe"), Confirmation::Declined);
}

#[test]
fn an_answer_surrounded_by_whitespace_is_read_as_the_word_it_holds() {
    assert_eq!(Confirmation::from("  y \n"), Confirmation::Proceed);
}
