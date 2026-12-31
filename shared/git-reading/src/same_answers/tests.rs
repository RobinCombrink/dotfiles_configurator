use std::num::NonZeroUsize;
use std::path::Path;

use child_answer::ask_feeding;
use child_answer::git_environment::git_command;
use git_seeding::{DEFAULT_BRANCH, a_clone_of, a_commit, a_repository, file_url_of, git, head_of};
use seeding::Seeding;
use strum::VariantArray;
use tempfile::TempDir;

use super::*;
use crate::EntryFault;

const SUBMODULE: &str = "2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2";
const SUBMODULE_MOVED: &str = "91c0f5d36b1e4a72c8d90e3f5ab764120fd8c3b5";

#[track_caller]
fn compared_between(read: &Path, asked: &Path) -> Comparison {
    Sides { read, asked }
        .compared()
        .expect("both sides can be asked")
}

fn kinds_differing(comparison: &Comparison) -> Vec<ReadKind> {
    let mut kinds: Vec<ReadKind> = comparison.differences().map(|(kind, _)| kind).collect();
    kinds.dedup();
    kinds
}

fn a_history_of_every_kind_of_entry_and_a_merge(seeding: &mut Seeding) -> TempDir {
    let repository = a_repository(seeding);
    let at = repository.path();
    for (file, contents) in [("notes/ledger.txt", "one\n"), ("run.sh", "run\n")] {
        a_commit(seeding).holding(file, contents).made_in(at);
    }
    git(at, &["switch", "--quiet", "--create", "side"]);
    a_commit(seeding).holding("side.txt", "aside\n").made_in(at);
    git(at, &["switch", "--quiet", DEFAULT_BRANCH]);
    git(at, &["update-index", "--chmod=+x", "run.sh"]);
    let target = git(at, &["rev-parse", "HEAD:notes/ledger.txt"]);
    for entry in [
        format!("120000,{target},link"),
        format!("160000,{SUBMODULE},vendored"),
    ] {
        git(at, &["update-index", "--add", "--cacheinfo", &entry]);
    }
    git(at, &["commit", "--quiet", "--message", "chore: entries"]);
    git(at, &["mv", "notes/ledger.txt", "renamed.txt"]);
    git(at, &["commit", "--quiet", "--message", "chore: rename"]);
    git(at, &["merge", "--quiet", "--no-edit", "side"]);
    git(at, &["tag", "-a", "-m", "release", "v1"]);
    repository
}

#[test]
fn one_repository_read_both_ways_agrees_and_counts_what_it_read() {
    let repository = a_history_of_every_kind_of_entry_and_a_merge(&mut seeding::seeding!());

    let comparison = compared(repository.path()).expect("both sides can be asked");

    assert_eq!(comparison.commits(), 5);
    assert_eq!(
        comparison.verdicts().collect::<Vec<_>>(),
        [
            (ReadKind::RevisionResolution, 10),
            (ReadKind::Blob, 6),
            (ReadKind::TreeListing, 5),
            (ReadKind::Reference, 3),
            (ReadKind::MergeBase, 5),
            (ReadKind::TreeDiff, 4),
            (ReadKind::TrackedCommit, 1),
            (ReadKind::Presence, 12),
            (ReadKind::Shallowness, 1),
        ]
        .map(|(kind, reads)| {
            let reads = NonZeroUsize::new(reads).expect("at least one read");
            (kind, Verdict::Agreed { reads })
        })
    );
    assert!(comparison.agreed());
}

#[test]
fn a_difference_planted_in_each_kind_of_read_is_reported_under_that_kind() {
    let mut seeding = seeding::seeding!();
    let read = a_repository(&mut seeding);
    let first = a_commit(&mut seeding)
        .holding("ledger.txt", "one\n")
        .made_in(read.path());
    git(read.path(), &["switch", "--quiet", "--create", "side"]);
    let aside = a_commit(&mut seeding)
        .holding("ledger.txt", "two\n")
        .made_in(read.path());
    git(read.path(), &["switch", "--quiet", DEFAULT_BRANCH]);
    let head = a_commit(&mut seeding)
        .holding("ledger.txt", "three\n")
        .made_in(read.path());
    let beside = TempDir::new().expect("a directory for the clone");
    let asked = beside.path().join("asked");
    a_clone_of(&mut seeding, read.path(), &asked);
    let replacement = git(
        &asked,
        &[
            "commit-tree",
            "-p",
            aside.as_str(),
            "-m",
            "chore: planted",
            &format!("{}^{{tree}}", first.as_str()),
        ],
    );
    git(&asked, &["replace", head.as_str(), &replacement]);
    let [one, two] = [&first, &aside].map(|commit| {
        git(
            &asked,
            &["rev-parse", &format!("{}:ledger.txt", commit.as_str())],
        )
    });
    git(&asked, &["replace", &one, &two]);
    std::fs::write(asked.join(".git/shallow"), format!("{first}\n"))
        .expect("the shallow boundary is writable");

    let comparison = compared_between(read.path(), &asked);

    assert_eq!(
        kinds_differing(&comparison),
        ReadKind::VARIANTS,
        "{comparison}"
    );
}

#[test]
fn a_difference_names_what_was_asked_and_both_answers() {
    let mut seeding = seeding::seeding!();
    let read = a_repository(&mut seeding);
    let first = a_commit(&mut seeding).made_in(read.path());
    let beside = TempDir::new().expect("a directory for the clone");
    let asked = beside.path().join("asked");
    a_clone_of(&mut seeding, read.path(), &asked);
    for reference in git(&asked, &["for-each-ref", "--format=%(refname)"]).lines() {
        if reference != "refs/heads/main" {
            git(&asked, &["update-ref", "--no-deref", "-d", reference]);
        }
    }
    let moved = a_commit(&mut seeding).made_in(read.path());

    let comparison = compared_between(read.path(), &asked);

    let reported: Vec<(ReadKind, &Difference)> = comparison.differences().collect();
    let [
        (
            ReadKind::Reference,
            Difference {
                asked: about,
                disagreement:
                    Disagreement::Answered {
                        git_reading: Some(read_answer),
                        git: Some(git_answer),
                    },
            },
        ),
    ] = reported.as_slice()
    else {
        panic!("expected one moved ref, got {reported:?}");
    };
    assert_eq!(about, "refs/heads/main");
    assert_eq!(read_answer, moved.as_str().as_bytes());
    assert_eq!(git_answer, first.as_str().as_bytes());
}

#[test]
fn a_blob_not_fetched_is_a_difference_carrying_the_fault() {
    let mut seeding = seeding::seeding!();
    let asked = a_repository(&mut seeding);
    let commit = a_commit(&mut seeding)
        .holding("ledger.txt", "one\n")
        .made_in(asked.path());
    git(asked.path(), &["config", "uploadpack.allowFilter", "true"]);
    let read = TempDir::new().expect("a directory for the clone");
    git(
        read.path(),
        &[
            "clone",
            "--quiet",
            "--no-checkout",
            "--filter=blob:none",
            &file_url_of(asked.path()),
            ".",
        ],
    );

    let comparison = compared_between(read.path(), asked.path());

    let unreadable: Vec<&Difference> = comparison
        .differences()
        .filter(|(kind, _)| *kind == ReadKind::Blob)
        .map(|(_, difference)| difference)
        .collect();
    let [
        Difference {
            asked: about,
            disagreement:
                Disagreement::Unreadable(Unreadable::Entry {
                    fault: EntryFault::NotFetched(_),
                    ..
                }),
        },
    ] = unreadable.as_slice()
    else {
        panic!("expected a blob not fetched, got {unreadable:?}");
    };
    assert_eq!(about, &format!("{}:ledger.txt", commit.as_str()));
}

#[test]
fn a_blob_neither_side_holds_is_reported_and_never_fetched() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    let commit = a_commit(&mut seeding)
        .touching("ledger.txt")
        .made_in(origin.path());
    git(origin.path(), &["config", "uploadpack.allowFilter", "true"]);
    let clone = TempDir::new().expect("a directory for the clone");
    git(
        clone.path(),
        &[
            "clone",
            "--quiet",
            "--no-checkout",
            "--filter=blob:none",
            &file_url_of(origin.path()),
            ".",
        ],
    );
    let stored = || git(clone.path(), &["count-objects", "-v"]);
    let before = stored();

    let comparison = compared(clone.path()).expect("both sides can be asked");

    assert_eq!(stored(), before);
    let differences: Vec<(ReadKind, &Difference)> = comparison.differences().collect();
    let [
        (
            ReadKind::Blob,
            Difference {
                asked,
                disagreement:
                    Disagreement::Unreadable(Unreadable::Entry {
                        fault: EntryFault::NotFetched(_),
                        ..
                    }),
            },
        ),
    ] = differences.as_slice()
    else {
        panic!("expected the one blob to be reported, got {differences:?}");
    };
    assert_eq!(asked, &format!("{commit}:ledger.txt"));
}

#[track_caller]
pub(super) fn a_commit_of_paths(repository: &Path, paths: &[&[u8]]) -> Commit {
    let held = git(repository, &["ls-tree", "-r", "--object-only", "HEAD"]);
    let blob = held.lines().next().expect("HEAD holds a blob");
    let mut listing = Vec::new();
    for path in paths {
        listing.extend_from_slice(format!("100644 blob {blob}\t").as_bytes());
        listing.extend_from_slice(path);
        listing.push(0);
    }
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
    let commit = git(repository, &["commit-tree", "-m", "chore: paths", tree]);
    git(repository, &["update-ref", "HEAD", &commit]);
    Commit::try_from(commit).expect("git names a full commit")
}

#[test]
fn every_path_that_is_not_utf_8_is_a_difference_naming_its_own_bytes() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let at = repository.path();
    a_commit(&mut seeding).made_in(at);
    let commit = a_commit_of_paths(at, &[b"\xfe.txt", b"\xff.txt"]);

    let comparison = compared(at).expect("both sides can be asked");

    let blobs: Vec<&Difference> = comparison
        .differences()
        .filter(|(kind, _)| *kind == ReadKind::Blob)
        .map(|(_, difference)| difference)
        .collect();
    let [
        Difference {
            asked: one,
            disagreement: Disagreement::PathNotUtf8(_),
        },
        Difference {
            asked: other,
            disagreement: Disagreement::PathNotUtf8(_),
        },
    ] = blobs.as_slice()
    else {
        panic!("expected each path to be refused, got {blobs:?}");
    };
    assert_eq!(one, &format!("{commit}:\\xfe.txt"));
    assert_eq!(other, &format!("{commit}:\\xff.txt"));
}

#[test]
fn a_submodule_the_repository_asks_git_to_ignore_is_compared_all_the_same() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let at = repository.path();
    a_commit(&mut seeding)
        .holding(
            ".gitmodules",
            "[submodule \"vendored\"]\n\tpath = vendored\n\turl = ../vendored\n\tignore = all\n",
        )
        .made_in(at);
    for submodule in [SUBMODULE, SUBMODULE_MOVED] {
        git(
            at,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{submodule},vendored"),
            ],
        );
        let tree = git(at, &["write-tree"]);
        let commit = git(
            at,
            &["commit-tree", "-p", "HEAD", "-m", "chore: vendor", &tree],
        );
        git(at, &["update-ref", "HEAD", &commit]);
    }

    let comparison = compared(at).expect("both sides can be asked");

    assert!(comparison.agreed(), "{comparison}");
}

#[test]
fn a_commit_git_reading_does_not_hold_is_a_difference_in_every_read_of_it() {
    let mut seeding = seeding::seeding!();
    let read = a_repository(&mut seeding);
    let asked = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(asked.path());

    let comparison = compared_between(read.path(), asked.path());

    assert_eq!(
        kinds_differing(&comparison),
        [
            ReadKind::RevisionResolution,
            ReadKind::Blob,
            ReadKind::TreeListing,
            ReadKind::Reference,
            ReadKind::Presence,
        ]
    );
}

#[test]
fn a_git_that_cannot_answer_stops_the_run_rather_than_agreeing() {
    let mut seeding = seeding::seeding!();
    let read = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(read.path());
    let without_commits = a_repository(&mut seeding);

    let refused = Sides {
        read: read.path(),
        asked: without_commits.path(),
    }
    .compared()
    .expect_err("there is no history to compare");

    let NotCompared::Git(GitUnanswered::Refused(_)) = &refused else {
        panic!("expected git to refuse, got {refused:?}");
    };
}

#[test]
fn comparing_leaves_the_repository_as_it_was() {
    let repository = a_history_of_every_kind_of_entry_and_a_merge(&mut seeding::seeding!());
    let state = || {
        (
            head_of(repository.path()),
            git(repository.path(), &["for-each-ref"]),
            git(repository.path(), &["count-objects", "-v"]),
            git(repository.path(), &["ls-files", "--stage", "--debug"]),
        )
    };
    let before = state();

    compared(repository.path()).expect("both sides can be asked");

    assert_eq!(state(), before);
}
