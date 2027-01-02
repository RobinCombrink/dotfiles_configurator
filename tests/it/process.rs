use std::{
    path::Path,
    process::{Command, Output},
};

fn ran(arguments: &[&str], home: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dotfiles_configurator"))
        .args(arguments)
        .env("USERPROFILE", home)
        .env("HOME", home)
        .output()
        .expect("the program starts")
}

#[test]
fn asking_for_its_version_exits_zero_with_the_answer_on_standard_output() {
    let home = tempfile::tempdir().expect("a home");

    let ran = ran(&["--version"], home.path());

    assert_eq!(ran.status.code(), Some(0), "{ran:?}");
    assert!(!ran.stdout.is_empty(), "{ran:?}");
    assert!(ran.stderr.is_empty(), "{ran:?}");
}

#[test]
fn an_argument_it_does_not_take_exits_two_with_the_refusal_on_standard_error() {
    let home = tempfile::tempdir().expect("a home");

    let ran = ran(&["plan", "--yes"], home.path());

    assert_eq!(ran.status.code(), Some(2), "{ran:?}");
    assert!(ran.stdout.is_empty(), "{ran:?}");
    assert!(!ran.stderr.is_empty(), "{ran:?}");
}

#[test]
fn a_run_that_fails_exits_one_with_the_failure_on_standard_error() {
    let directory = tempfile::tempdir().expect("a directory");
    let occupied = directory.path().join("home");
    std::fs::write(&occupied, "a file where the home should be").expect("a file");

    let ran = ran(&["plan"], &occupied);

    assert_eq!(ran.status.code(), Some(1), "{ran:?}");
    assert!(ran.stdout.is_empty(), "{ran:?}");
    assert!(!ran.stderr.is_empty(), "{ran:?}");
}
