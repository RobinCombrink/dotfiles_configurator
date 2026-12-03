use super::*;
use crate::reference::BranchName;

const A_REPOSITORY_AND_ONE_WORKTREE: &str = "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/invoices
HEAD 2222222222222222222222222222222222222222
branch refs/heads/worktree-invoices
";

fn on_branch(name: &str) -> RegisteredHead {
    RegisteredHead::On(Head::Branch(
        BranchName::try_from(name).expect("a branch name for a test fixture"),
    ))
}

#[test]
fn the_repositorys_own_checkout_is_read_apart_from_the_worktrees_it_holds() {
    let listing = listed_in(A_REPOSITORY_AND_ONE_WORKTREE);

    assert_eq!(
        listing
            .main
            .expect("the repository's own checkout")
            .checkout,
        PathBuf::from("/repositories/billing")
    );
    assert_eq!(listing.linked.len(), 1);
}

#[test]
fn a_worktree_is_read_with_the_branch_its_work_is_on() {
    let listing = listed_in(A_REPOSITORY_AND_ONE_WORKTREE);

    assert_eq!(listing.linked[0].head, on_branch("worktree-invoices"));
}

#[test]
fn a_worktree_on_a_ref_outside_the_local_branches_is_read_as_on_that_ref_rather_than_a_branch() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/notes
HEAD 2222222222222222222222222222222222222222
branch refs/notes/ledger
",
    );

    assert_eq!(
        listing.linked[0].head,
        RegisteredHead::On(Head::OtherRef(
            RefName::try_from("refs/notes/ledger").expect("a ref for a test fixture")
        ))
    );
}

#[test]
fn a_worktree_whose_branch_line_names_no_ref_is_dropped_but_still_named() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/odd
HEAD 2222222222222222222222222222222222222222
branch heads/odd
",
    );

    assert_eq!(
        (listing.linked.len(), listing.named.len()),
        (0, 2),
        "{listing:?}"
    );
}

#[test]
fn a_worktree_on_no_branch_is_read_as_detached_at_the_commit_it_holds() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /tmp/spike
HEAD 2c04342eddbc8c38cdb898a79fb474cf622128f6
detached
",
    );

    assert_eq!(
        listing.linked[0].head,
        RegisteredHead::On(Head::Detached(
            Commit::try_from("2c04342eddbc8c38cdb898a79fb474cf622128f6")
                .expect("a commit for a test fixture")
        ))
    );
}

#[test]
fn a_detached_worktree_whose_head_is_no_commit_is_named_rather_than_dropped() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /tmp/spike
HEAD not-a-commit
detached
",
    );

    assert_eq!(
        listing.linked[0].head,
        RegisteredHead::DetachedAtNoCommitGitWouldName {
            spelled: "not-a-commit".to_owned()
        }
    );
}

#[test]
fn a_stanza_naming_no_head_at_all_is_dropped_rather_than_read_as_detached_at_no_commit() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/mystery
",
    );

    assert!(listing.linked.is_empty(), "{:?}", listing.linked);
}

#[test]
fn a_checkout_whose_stanza_was_dropped_is_still_named_as_one_git_knows_of() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/mystery
",
    );

    assert!(listing.named.contains(&PathBuf::from(
        "/repositories/billing/.claude/worktrees/mystery"
    )));
}

#[test]
fn a_bare_repository_is_read_as_bare_rather_than_detached_at_no_commit() {
    let listing = listed_in(
        "\
worktree /repositories/billing.git
bare
",
    );

    assert_eq!(
        listing.main.expect("the repository's own checkout").head,
        RegisteredHead::Bare
    );
}

#[test]
fn a_worktree_whose_checkout_git_cannot_find_is_read_as_prunable() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing.worktrees/copilot
HEAD 2222222222222222222222222222222222222222
branch refs/heads/copilot
prunable gitdir file points to non-existent location
",
    );

    assert_eq!(
        listing.linked[0].state,
        State::Prunable {
            reason: "gitdir file points to non-existent location".to_owned()
        }
    );
}

#[test]
fn a_locked_worktree_is_read_with_the_reason_the_lock_gave() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/archive
HEAD 2222222222222222222222222222222222222222
branch refs/heads/archive
locked an agent is still working here
",
    );

    assert_eq!(
        listing.linked[0].state,
        State::Locked {
            reason: Some("an agent is still working here".to_owned())
        }
    );
}

#[test]
fn a_lock_that_gave_no_reason_is_still_a_lock() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/archive
HEAD 2222222222222222222222222222222222222222
branch refs/heads/archive
locked
",
    );

    assert_eq!(listing.linked[0].state, State::Locked { reason: None });
}

#[test]
fn a_worktree_that_is_both_locked_and_prunable_is_honoured_as_locked() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/archive
HEAD 2222222222222222222222222222222222222222
branch refs/heads/archive
locked an agent is still working here
prunable gitdir file points to non-existent location
",
    );

    assert_eq!(
        listing.linked[0].state,
        State::Locked {
            reason: Some("an agent is still working here".to_owned())
        }
    );
}

#[test]
fn a_repository_holding_no_worktrees_lists_only_its_own_checkout() {
    let listing = listed_in(
        "\
worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main
",
    );

    assert!(listing.linked.is_empty());
}

#[test]
fn a_listing_nothing_could_be_read_from_names_no_checkout_at_all() {
    assert_eq!(listed_in(""), Listing::default());
}

#[test]
fn a_bare_repository_holding_a_worktree_still_reads_that_worktree() {
    let listing = listed_in(
        "\
worktree /repositories/billing.git
bare

worktree /repositories/billing/.claude/worktrees/invoices
HEAD 2222222222222222222222222222222222222222
branch refs/heads/worktree-invoices
",
    );

    assert_eq!(
        listing.linked[0].checkout,
        PathBuf::from("/repositories/billing/.claude/worktrees/invoices")
    );
}

#[test]
fn the_registrations_are_the_repositorys_own_checkout_then_its_worktrees() {
    let listing = listed_in(A_REPOSITORY_AND_ONE_WORKTREE);

    assert_eq!(
        listing
            .registrations()
            .map(|registration| registration.checkout.clone())
            .collect::<Vec<_>>(),
        [
            PathBuf::from("/repositories/billing"),
            PathBuf::from("/repositories/billing/.claude/worktrees/invoices")
        ]
    );
}

#[test]
fn only_a_prunable_registration_is_prunable() {
    let listing = listed_in(
        "worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/gone
HEAD 2222222222222222222222222222222222222222
branch refs/heads/gone
prunable gitdir file points to non-existent location

worktree /repositories/billing/.claude/worktrees/archive
HEAD 3333333333333333333333333333333333333333
branch refs/heads/archive
locked an agent is still working here
",
    );

    assert_eq!(
        listing
            .registrations()
            .map(Registration::is_prunable)
            .collect::<Vec<_>>(),
        [false, true, false]
    );
}

#[test]
fn only_a_registration_on_a_branch_names_one() {
    let listing = listed_in(
        "worktree /repositories/billing
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /repositories/billing/.claude/worktrees/loose
HEAD 2222222222222222222222222222222222222222
detached
",
    );

    assert_eq!(
        listing
            .registrations()
            .map(|registration| registration.branch().cloned())
            .collect::<Vec<_>>(),
        [
            Some(BranchName::try_from("main").expect("a branch name")),
            None
        ]
    );
}
