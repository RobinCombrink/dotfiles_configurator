use std::io::{self, Read};
use std::process::{Command, Stdio};

use child_answer::git_environment::unredirected;
use child_answer::spawn_attached;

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
fn a_started_child_is_handed_back_for_its_caller_to_wait_on() {
    let mut started = spawn_attached(&mut exiting_with("4")).expect("a shell starts");

    let exited = started.wait().expect("the child is held");

    assert_eq!(exited.code(), Some(4));
}

#[test]
fn a_started_child_keeps_the_streams_its_caller_gave_it() {
    let mut speaking = asking("git", &["--version"]);
    speaking.stdout(Stdio::piped());

    let mut started = spawn_attached(&mut speaking).expect("git is on PATH");
    let mut said = String::new();
    started
        .stdout
        .take()
        .expect("the piped stdout is the caller's")
        .read_to_string(&mut said)
        .expect("git speaks text");
    started.wait().expect("the child is held");

    assert!(said.starts_with("git version"), "{said}");
}

#[test]
fn a_program_that_is_not_there_could_not_be_started() {
    let refused = spawn_attached(&mut asking("definitely-not-a-real-binary-xyz", &[]))
        .map(|_| ())
        .unwrap_err();

    assert_eq!(refused.cause().kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_failed_start_names_the_whole_invocation_that_was_attempted() {
    let refused = spawn_attached(&mut asking(
        "definitely-not-a-real-binary-xyz",
        &["serve", "--stdio"],
    ))
    .map(|_| ())
    .unwrap_err();

    assert_eq!(
        refused.invocation(),
        "definitely-not-a-real-binary-xyz serve --stdio"
    );
}
