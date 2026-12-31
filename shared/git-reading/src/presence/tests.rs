use std::path::Path;

use git_seeding::{a_commit, a_committed_repository, a_repository, file_url_of, git, head_of};
use tempfile::TempDir;

use super::*;

const NOWHERE: &str = "2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2";

fn named(object: &str) -> Commit {
    Commit::try_from(object).expect("a full object id")
}

#[track_caller]
fn presence(directory: &Path, commit: &Commit) -> Presence {
    Repository::open(directory)
        .expect("gix opens the repository")
        .presence(commit)
        .expect("the store reads")
}

#[track_caller]
fn is_shallow(directory: &Path) -> bool {
    Repository::open(directory)
        .expect("gix opens the repository")
        .is_shallow()
        .expect("the shallow boundary reads")
}

fn cloned(origin: &Path, options: &[&str]) -> TempDir {
    let clone = TempDir::new().expect("a directory for the clone");
    let url = file_url_of(origin);
    let mut arguments = vec!["clone", "--quiet"];
    arguments.extend(options);
    arguments.extend([url.as_str(), "."]);
    git(clone.path(), &arguments);
    clone
}

#[test]
fn a_commit_held_loose_or_packed_is_present() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let commit = head_of(repository.path());

    let loose = presence(repository.path(), &commit);
    git(repository.path(), &["repack", "-a", "-d", "--quiet"]);
    let packed = presence(repository.path(), &commit);

    assert_eq!([loose, packed], [Presence::Present, Presence::Present]);
}

#[test]
fn an_id_no_object_has_is_absent() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    assert_eq!(
        presence(repository.path(), &named(NOWHERE)),
        Presence::Absent
    );
}

#[test]
fn an_id_of_another_kind_of_object_is_not_a_commit_and_says_which_it_is() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let at = repository.path();
    a_commit(&mut seeding).touching("ledger.txt").made_in(at);
    git(at, &["tag", "-a", "-m", "release", "v1"]);

    let kinds = ["HEAD:ledger.txt", "HEAD^{tree}", "refs/tags/v1"]
        .map(|object| presence(at, &named(&git(at, &["rev-parse", object]))));

    assert_eq!(
        kinds,
        [ObjectKind::Blob, ObjectKind::Tree, ObjectKind::Tag]
            .map(|kind| Presence::NotACommit { kind })
    );
}

#[test]
fn a_commit_whose_object_is_damaged_is_unreadable_naming_it() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let commit = head_of(repository.path());
    let (directory, file) = commit.as_str().split_at(2);
    let object = repository
        .path()
        .join(".git/objects")
        .join(directory)
        .join(file);
    std::fs::remove_file(&object).expect("the object is loose");
    std::fs::write(&object, "not an object").expect("the object is writable");

    let refused = Repository::open(repository.path())
        .expect("gix opens the repository")
        .presence(&commit)
        .expect_err("the object is damaged");

    let Unreadable::Presence {
        of,
        fault: PresenceFault::Store(_),
    } = &refused
    else {
        panic!("expected the commit to be unreadable, got {refused:?}");
    };
    assert_eq!(of, &commit);
}

#[test]
fn a_clone_cut_to_one_commit_is_shallow_and_a_whole_one_is_not() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    for _ in 0..3 {
        a_commit(&mut seeding).made_in(origin.path());
    }

    let cut = cloned(origin.path(), &["--depth", "1"]);
    let whole = cloned(origin.path(), &[]);

    assert!(is_shallow(cut.path()));
    assert!(!is_shallow(whole.path()));
}

#[test]
fn a_clone_deepened_to_its_whole_history_is_no_longer_shallow() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    for _ in 0..3 {
        a_commit(&mut seeding).made_in(origin.path());
    }
    let clone = cloned(origin.path(), &["--depth", "1"]);

    git(clone.path(), &["fetch", "--quiet", "--unshallow"]);

    assert!(!is_shallow(clone.path()));
}
