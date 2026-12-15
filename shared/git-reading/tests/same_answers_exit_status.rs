use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use child_answer::git_environment::{git_command, unredirected};
use child_answer::{Answered, ask, ask_feeding};
use git_seeding::{a_commit, a_committed_repository, a_repository, git};
use tempfile::TempDir;

const AGREED: i32 = 0;
const DIFFERED: i32 = 1;
const NOT_COMPARED: i32 = 2;

fn program() -> PathBuf {
    let test = std::env::current_exe().expect("this test binary's own path");
    let built = format!("same-answers{}", std::env::consts::EXE_SUFFIX);
    test.ancestors()
        .map(|above| above.join("examples").join(&built))
        .find(|program| program.is_file())
        .expect("`cargo test -p git-reading` builds the example, and `--test` alone does not")
}

#[track_caller]
fn asked_with(arguments: &[&OsStr]) -> Answered {
    ask(unredirected(program()).args(arguments)).expect("the program starts")
}

#[track_caller]
fn assert_nothing_was_compared(answered: &Answered, complaint: &str) {
    let complained = String::from_utf8_lossy(&answered.stderr);
    assert_eq!(answered.status.code(), Some(NOT_COMPARED), "{complained}");
    assert!(complained.contains(complaint), "{complained}");
    assert!(answered.stdout.is_empty(), "{answered:?}");
}

#[track_caller]
fn with_a_path_that_is_not_utf_8(repository: &Path) {
    let blob = git(repository, &["rev-parse", "HEAD:ledger.txt"]);
    let mut listing = format!("100644 blob {blob}\t").into_bytes();
    listing.extend_from_slice(b"\xff.txt\0");
    let made = ask_feeding(
        git_command()
            .arg("-C")
            .arg(repository)
            .args(["mktree", "-z"]),
        &listing,
    )
    .expect("git is on PATH")
    .required()
    .expect("git stores the tree");
    let tree = made.said().expect("git speaks text").trim();
    let commit = git(repository, &["commit-tree", "-m", "chore: path", tree]);
    git(repository, &["update-ref", "HEAD", &commit]);
}

#[test]
fn a_repository_both_sides_read_alike_exits_0_with_the_report() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    let answered = asked_with(&[repository.path().as_os_str()]);

    let report = String::from_utf8_lossy(&answered.stdout);
    assert_eq!(answered.status.code(), Some(AGREED), "{answered:?}");
    assert!(report.starts_with("commits read: 1\n"), "{report}");
}

#[test]
fn a_repository_the_sides_read_differently_exits_1_with_the_difference() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    a_commit(&mut seeding)
        .touching("ledger.txt")
        .made_in(repository.path());
    with_a_path_that_is_not_utf_8(repository.path());

    let answered = asked_with(&[repository.path().as_os_str()]);

    let report = String::from_utf8_lossy(&answered.stdout);
    assert_eq!(answered.status.code(), Some(DIFFERED), "{answered:?}");
    assert!(report.contains(":\\xff.txt: "), "{report}");
}

#[test]
fn a_directory_in_no_repository_exits_2_saying_nothing_was_compared() {
    let nowhere = TempDir::new().expect("a directory in no repository");

    assert_nothing_was_compared(
        &asked_with(&[nowhere.path().as_os_str()]),
        "nothing was compared: ",
    );
}

#[test]
fn any_count_of_arguments_but_one_exits_2_with_the_usage() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let one = repository.path().as_os_str();

    for arguments in [&[][..], &[one, one]] {
        assert_nothing_was_compared(&asked_with(arguments), "usage: same-answers <repository>");
    }
}
