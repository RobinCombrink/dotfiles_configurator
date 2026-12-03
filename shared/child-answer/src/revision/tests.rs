use super::*;
use crate::seeders::{answered, commit_spelling, invocation, non_zero_exit_code, word};
use seeding::rand::RngExt;

#[test]
fn a_commit_git_names_on_its_own_line_is_the_commit_resolved() {
    let mut seeding = seeding::seeding!();
    let spelled = commit_spelling(&mut seeding);
    let said = format!("{spelled}\n");

    let resolved = commit_named_by(answered(&invocation(&mut seeding), 0, said.as_bytes(), b""));

    assert_eq!(
        resolved
            .map(String::from)
            .map_err(|unresolved| unresolved.to_string()),
        Ok(spelled)
    );
}

#[test]
fn an_answer_that_exited_non_zero_is_refused_by_git() {
    let mut seeding = seeding::seeding!();
    let code = non_zero_exit_code(&mut seeding);
    let said = format!("{}\n", commit_spelling(&mut seeding));

    let resolved = commit_named_by(answered(
        &invocation(&mut seeding),
        code,
        said.as_bytes(),
        b"",
    ));

    let Err(Unresolved::Refused(_)) = resolved else {
        panic!("expected git to refuse, got {resolved:?}");
    };
}

#[test]
fn an_answer_in_bytes_that_are_not_text_names_no_commit() {
    let mut seeding = seeding::seeding!();
    let mut said = commit_spelling(&mut seeding).into_bytes();
    said.push(0xff);

    let resolved = commit_named_by(answered(&invocation(&mut seeding), 0, &said, b""));

    let Err(Unresolved::NotText(_)) = resolved else {
        panic!("expected bytes that are not text, got {resolved:?}");
    };
}

#[test]
fn an_answer_that_is_not_spelled_as_a_commit_is_refused_naming_what_was_said() {
    let mut seeding = seeding::seeding!();
    let said = word(&mut seeding);

    let resolved = commit_named_by(answered(&invocation(&mut seeding), 0, said.as_bytes(), b""));

    let Err(Unresolved::NotACommit(not_a_commit)) = resolved else {
        panic!("expected an answer that is not a commit, got {resolved:?}");
    };
    assert_eq!(not_a_commit.spelled(), said);
}

#[test]
fn an_ancestry_check_git_answered_with_success_is_contained() {
    let mut seeding = seeding::seeding!();

    let contained = containment(answered(&invocation(&mut seeding), 0, b"", b""));

    assert_eq!(
        contained.map_err(|unanswered| unanswered.to_string()),
        Ok(true)
    );
}

#[test]
fn an_ancestry_check_git_answered_not_an_ancestor_is_not_contained() {
    let mut seeding = seeding::seeding!();

    let contained = containment(answered(&invocation(&mut seeding), 1, b"", b""));

    assert_eq!(
        contained.map_err(|unanswered| unanswered.to_string()),
        Ok(false)
    );
}

#[test]
fn an_ancestry_check_git_could_not_answer_is_refused_naming_its_complaint() {
    let mut seeding = seeding::seeding!();
    let code = seeding.random_range(2..=125);
    let complaint = word(&mut seeding);

    let contained = containment(answered(
        &invocation(&mut seeding),
        code,
        b"",
        complaint.as_bytes(),
    ));

    let Err(unanswered @ AncestryUnanswered::Refused(_)) = contained else {
        panic!("expected git to refuse, got {contained:?}");
    };
    assert_eq!(unanswered.complaint(), complaint);
}
