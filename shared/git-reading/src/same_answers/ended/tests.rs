use git_seeding::{a_commit, a_committed_repository, a_repository};
use tempfile::TempDir;

use super::super::tests::a_commit_of_paths;
use super::*;

#[derive(Debug)]
struct Told {
    status: u8,
    output: String,
    complaints: String,
}

#[track_caller]
fn told_after(arguments: &[&Path]) -> Told {
    let (mut output, mut complaints) = (Vec::new(), Vec::new());
    let arguments = arguments.iter().map(|one| one.as_os_str().to_owned());
    let status = Ended::after(arguments)
        .told(&mut output, &mut complaints)
        .expect("memory takes what is written");
    let [output, complaints] =
        [output, complaints].map(|said| String::from_utf8(said).expect("it speaks text"));
    Told {
        status,
        output,
        complaints,
    }
}

#[test]
fn a_repository_both_sides_read_alike_ends_in_0_with_the_report() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    let told = told_after(&[repository.path()]);

    assert_eq!(told.status, 0, "{told:?}");
    assert!(told.output.starts_with("commits read: 1\n"), "{told:?}");
    assert_eq!(told.complaints, "");
}

#[test]
fn a_repository_the_sides_read_differently_ends_in_1_with_the_difference() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(repository.path());
    a_commit_of_paths(repository.path(), &[b"\xff.txt"]);

    let told = told_after(&[repository.path()]);

    assert_eq!(told.status, 1, "{told:?}");
    assert!(told.output.contains(":\\xff.txt: "), "{told:?}");
    assert_eq!(told.complaints, "");
}

#[test]
fn a_directory_in_no_repository_ends_in_2_saying_nothing_was_compared() {
    let nowhere = TempDir::new().expect("a directory in no repository");

    let told = told_after(&[nowhere.path()]);

    assert_eq!(told.status, 2, "{told:?}");
    assert_eq!(told.output, "");
    assert!(
        told.complaints.starts_with("nothing was compared: "),
        "{told:?}"
    );
}

#[test]
fn any_count_of_arguments_but_one_ends_in_2_with_the_usage() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    for arguments in [&[][..], &[repository.path(), repository.path()]] {
        let told = told_after(arguments);

        assert_eq!(told.status, 2, "{told:?}");
        assert_eq!(told.output, "");
        assert_eq!(told.complaints, "usage: same-answers <repository>\n");
    }
}
