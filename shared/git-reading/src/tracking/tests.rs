use std::path::Path;

use git_seeding::{
    ClonedRepository, DEFAULT_BRANCH, a_commit, a_repository,
    a_repository_cloned_from_a_bare_origin, git, head_of,
};
use seeding::Seeding;

use super::*;
use crate::ReferenceFault;

const NOWHERE: &str = "2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2";
const TRACKING_REF: &str = "refs/remotes/origin/main";

fn a_clone(seeding: &mut Seeding) -> ClonedRepository {
    a_repository_cloned_from_a_bare_origin(seeding)
}

fn default_branch() -> BranchName {
    BranchName::try_from(DEFAULT_BRANCH).expect("a branch name")
}

fn reference(name: &str) -> RefName {
    RefName::try_from(name).expect("a ref")
}

#[track_caller]
fn read(directory: &Path) -> Result<Tracking, Unreadable> {
    Repository::open(directory)
        .expect("gix opens the repository")
        .tracked_commit()
}

#[track_caller]
fn why_untracked(directory: &Path) -> Why {
    match read(directory).expect("the store reads") {
        Tracking::Untracked(why) => why,
        tracked @ Tracking::Tracked { .. } => panic!("expected no tracked commit, got {tracked:?}"),
    }
}

#[test]
fn a_branch_tracks_the_commit_its_tracking_ref_names_and_not_its_own() {
    let mut seeding = seeding::seeding!();
    let clone = a_clone(&mut seeding);
    let pushed = head_of(clone.path());
    a_commit(&mut seeding).made_in(clone.path());

    assert_eq!(
        read(clone.path()).expect("the store reads"),
        Tracking::Tracked {
            branch: default_branch(),
            upstream: reference(TRACKING_REF),
            commit: pushed,
        }
    );
}

#[test]
fn a_tracking_ref_kept_only_in_packed_refs_is_followed() {
    let clone = a_clone(&mut seeding::seeding!());
    let pushed = head_of(clone.path());
    git(clone.path(), &["pack-refs", "--all"]);

    let Tracking::Tracked { commit, .. } = read(clone.path()).expect("the store reads") else {
        panic!("expected a tracked commit");
    };

    assert_eq!(commit, pushed);
}

#[test]
fn a_tracking_ref_naming_an_annotated_tag_tracks_the_commit_it_tags() {
    let clone = a_clone(&mut seeding::seeding!());
    let pushed = head_of(clone.path());
    git(clone.path(), &["tag", "-a", "-m", "release", "v1"]);
    git(clone.path(), &["update-ref", TRACKING_REF, "refs/tags/v1"]);

    let Tracking::Tracked { commit, .. } = read(clone.path()).expect("the store reads") else {
        panic!("expected a tracked commit");
    };

    assert_eq!(commit, pushed);
}

#[test]
fn a_head_detached_at_a_commit_is_not_a_branch() {
    let clone = a_clone(&mut seeding::seeding!());
    git(clone.path(), &["switch", "--quiet", "--detach"]);

    assert_eq!(
        why_untracked(clone.path()),
        Why::NotABranch {
            head: OffBranch::Detached(head_of(clone.path())),
        }
    );
}

#[test]
fn a_head_on_a_ref_outside_the_branches_is_not_a_branch() {
    let clone = a_clone(&mut seeding::seeding!());
    git(clone.path(), &["symbolic-ref", "HEAD", TRACKING_REF]);

    assert_eq!(
        why_untracked(clone.path()),
        Why::NotABranch {
            head: OffBranch::OtherRef(reference(TRACKING_REF)),
        }
    );
}

#[test]
fn a_branch_with_no_commit_yet_is_unborn() {
    let repository = a_repository(&mut seeding::seeding!());

    assert_eq!(
        why_untracked(repository.path()),
        Why::Unborn {
            branch: default_branch(),
        }
    );
}

#[test]
fn a_branch_configured_to_follow_nothing_has_no_upstream() {
    let clone = a_clone(&mut seeding::seeding!());
    git(clone.path(), &["branch", "--unset-upstream"]);

    assert_eq!(
        why_untracked(clone.path()),
        Why::NoUpstream {
            branch: default_branch(),
        }
    );
}

#[test]
fn a_branch_following_a_local_branch_has_no_upstream() {
    let clone = a_clone(&mut seeding::seeding!());
    git(
        clone.path(),
        &[
            "switch",
            "--quiet",
            "--create",
            "side",
            "--track",
            DEFAULT_BRANCH,
        ],
    );

    assert_eq!(
        why_untracked(clone.path()),
        Why::NoUpstream {
            branch: BranchName::try_from("side").expect("a branch name"),
        }
    );
}

#[test]
fn a_tracking_ref_that_is_not_there_is_an_absent_upstream() {
    let clone = a_clone(&mut seeding::seeding!());
    git(clone.path(), &["update-ref", "-d", TRACKING_REF]);

    assert_eq!(
        why_untracked(clone.path()),
        Why::UpstreamAbsent {
            upstream: reference(TRACKING_REF),
        }
    );
}

#[test]
fn a_tracking_ref_naming_a_tree_is_an_upstream_that_is_not_a_commit() {
    let clone = a_clone(&mut seeding::seeding!());
    let tree = git(clone.path(), &["rev-parse", "HEAD^{tree}"]);
    git(clone.path(), &["update-ref", TRACKING_REF, &tree]);

    assert_eq!(
        why_untracked(clone.path()),
        Why::UpstreamNotACommit {
            upstream: reference(TRACKING_REF),
            kind: ObjectKind::Tree,
        }
    );
}

#[test]
fn a_tracking_ref_naming_a_missing_object_is_unreadable_rather_than_absent() {
    let clone = a_clone(&mut seeding::seeding!());
    let loose = clone.path().join(".git").join(TRACKING_REF);
    std::fs::write(loose, format!("{NOWHERE}\n")).expect("the tracking ref is writable");

    let refused = read(clone.path()).expect_err("the object is not there");

    let Unreadable::Reference {
        reference: read,
        fault: ReferenceFault::Store(_),
    } = &refused
    else {
        panic!("expected the tracking ref to be unreadable, got {refused:?}");
    };
    assert_eq!(read, &reference(TRACKING_REF));
}

#[test]
fn a_configured_upstream_that_is_no_ref_name_is_unreadable_naming_the_branch() {
    let clone = a_clone(&mut seeding::seeding!());
    git(
        clone.path(),
        &["config", "branch.main.merge", "refs/heads/two..dots"],
    );

    let refused = read(clone.path()).expect_err("the upstream is not a ref");

    let Unreadable::Upstream { of, .. } = &refused else {
        panic!("expected the upstream to be unreadable, got {refused:?}");
    };
    assert_eq!(of, &default_branch());
}
