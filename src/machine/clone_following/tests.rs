use {super::*, std::num::NonZeroU32};

const CLONE: &str = "clone";

fn stable() -> GitReferenceName {
    GitReferenceName::from("stable")
}

fn commit(digit: char) -> GitCommit {
    GitCommit::try_from(digit.to_string().repeat(40).as_str()).expect("40 hexadecimal digits")
}

fn declared() -> Option<CloneDepth> {
    Some(CloneDepth::from(NonZeroU32::MIN))
}

fn clean() -> CloneStanding {
    CloneStanding {
        has_unfinished_work: false,
        commit_on_no_reference: None,
        is_checked_out_in_another_worktree: false,
        history: LocalHistory::Whole,
        has_the_branch: true,
    }
}

fn depth_fetched(standing: CloneStanding) -> Result<Option<CloneDepth>, CloneHold> {
    standing.depth_to_fetch(Path::new(CLONE), &stable(), declared())
}

#[test]
fn a_clone_with_unfinished_work_is_held() {
    let standing = CloneStanding {
        has_unfinished_work: true,
        ..clean()
    };

    assert_eq!(
        depth_fetched(standing),
        Err(CloneHold::UnfinishedWork(CLONE.into()))
    );
}

#[test]
fn a_clone_on_a_commit_no_branch_holds_is_held_naming_the_commit() {
    let standing = CloneStanding {
        commit_on_no_reference: Some(commit('a')),
        ..clean()
    };

    assert_eq!(
        depth_fetched(standing),
        Err(CloneHold::CommitsOnNoBranch(commit('a')))
    );
}

#[test]
fn a_clone_whose_branch_another_worktree_has_checked_out_is_held() {
    let standing = CloneStanding {
        is_checked_out_in_another_worktree: true,
        ..clean()
    };

    assert_eq!(
        depth_fetched(standing),
        Err(CloneHold::CheckedOutInAnotherWorktree(stable()))
    );
}

#[test]
fn a_shallow_clone_without_the_branch_fetches_it_to_the_depth_declared() {
    let standing = CloneStanding {
        history: LocalHistory::Shallow,
        has_the_branch: false,
        ..clean()
    };

    assert_eq!(depth_fetched(standing), Ok(declared()));
}

#[test]
fn a_shallow_clone_holding_the_branch_fetches_every_commit_it_lacks() {
    let standing = CloneStanding {
        history: LocalHistory::Shallow,
        has_the_branch: true,
        ..clean()
    };

    assert_eq!(depth_fetched(standing), Ok(None));
}

#[test]
fn a_clone_with_its_whole_history_is_never_fetched_to_a_depth() {
    for has_the_branch in [false, true] {
        let standing = CloneStanding {
            has_the_branch,
            ..clean()
        };

        assert_eq!(depth_fetched(standing), Ok(None));
    }
}

#[test]
fn a_clone_without_the_branch_goes_to_the_tip() {
    assert_eq!(
        OwnBranch::Absent.destination(&stable(), commit('b')),
        Ok(commit('b'))
    );
}

#[test]
fn a_branch_whose_commits_are_held_elsewhere_moves_to_the_tip() {
    assert_eq!(
        OwnBranch::BehindWithItsCommitsHeldElsewhere.destination(&stable(), commit('b')),
        Ok(commit('b'))
    );
}

#[test]
fn a_branch_holding_the_tip_keeps_its_own_commits() {
    assert_eq!(
        OwnBranch::HoldsTheTip(commit('a')).destination(&stable(), commit('b')),
        Ok(commit('a'))
    );
}

#[test]
fn a_branch_holding_commits_nothing_else_holds_is_held_naming_them() {
    assert_eq!(
        OwnBranch::HoldsCommitsNothingElseHolds(commit('a')).destination(&stable(), commit('b')),
        Err(CloneHold::CommitsOnlyInTheClone {
            branch: stable(),
            commit: commit('a'),
        })
    );
}
