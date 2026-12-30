use std::io;
use std::process::Command;

use child_answer::git_environment::unredirected;
use child_answer::{ask, ask_feeding};

fn asking(program: &str, arguments: &[&str]) -> Command {
    let mut command = unredirected(program);
    command.args(arguments);
    command
}

fn exiting_with(code: &str) -> Command {
    if cfg!(windows) {
        asking("cmd", &["/c", "exit", code])
    } else {
        asking("sh", &["-c", &format!("exit {code}")])
    }
}

#[test]
fn a_fed_child_reads_the_whole_input_and_then_the_end_of_it() {
    let answered = ask_feeding(&mut asking("git", &["hash-object", "--stdin"]), b"hello\n");

    assert_eq!(
        answered
            .map_err(|refused| refused.to_string())
            .and_then(|answered| {
                answered
                    .said()
                    .map(|said| said.trim().to_owned())
                    .map_err(|refused| refused.to_string())
            }),
        Ok("ce013625030ba8dba906f756967f9e9ca394464a".to_owned())
    );
}

#[test]
fn a_child_that_exits_without_reading_its_input_answers_with_its_exit_status() {
    let unread = vec![b'x'; 8 * 1024 * 1024];

    let answered = ask_feeding(&mut exiting_with("5"), &unread);

    assert_eq!(
        answered
            .map(|answered| answered.status.code())
            .map_err(|refused| refused.to_string()),
        Ok(Some(5))
    );
}

#[test]
fn a_program_that_is_not_there_could_not_be_fed() {
    let refused = ask_feeding(&mut asking("definitely-not-a-real-binary-xyz", &[]), b"")
        .map(|answered| answered.status);

    assert_eq!(
        refused.map_err(|refused| refused.cause().kind()).err(),
        Some(io::ErrorKind::NotFound)
    );
}

#[test]
fn a_child_that_exited_non_zero_answered_rather_than_failing_to_be_asked() {
    let answered = ask(&mut exiting_with("3")).expect("a shell that exits is still an answer");

    assert!(!answered.succeeded());
}

#[test]
fn a_child_that_exited_non_zero_surrenders_the_code_it_exited_with() {
    let answered = ask(&mut exiting_with("3")).expect("a shell that exits is still an answer");

    assert_eq!(answered.status.code(), Some(3));
}

#[test]
fn a_program_that_is_not_there_could_not_be_asked_at_all() {
    let refused = ask(&mut asking("definitely-not-a-real-binary-xyz", &[])).unwrap_err();

    assert_eq!(refused.cause().kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_refusal_names_the_whole_invocation_that_was_attempted() {
    let refused = ask(&mut asking(
        "definitely-not-a-real-binary-xyz",
        &["worktree", "list"],
    ))
    .unwrap_err();

    assert_eq!(
        refused.invocation(),
        "definitely-not-a-real-binary-xyz worktree list"
    );
}
