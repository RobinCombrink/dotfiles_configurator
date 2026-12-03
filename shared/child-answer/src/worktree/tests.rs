use super::*;

#[test]
fn a_directory_holding_a_git_directory_is_a_checkouts_root() {
    let checkout = tempfile::tempdir().expect("a directory");
    std::fs::create_dir(checkout.path().join(".git")).expect("a git directory");

    let root = WorktreeRoot::at(checkout.path()).expect("a checkout's root");

    assert_eq!(root.as_path(), checkout.path());
}

#[test]
fn a_directory_holding_a_git_file_is_a_linked_worktrees_root() {
    let worktree = tempfile::tempdir().expect("a directory");
    std::fs::write(worktree.path().join(".git"), "gitdir: elsewhere\n").expect("a git file");

    let root = WorktreeRoot::at(worktree.path()).expect("a linked worktree's root");

    assert_eq!(root.as_path(), worktree.path());
}

#[test]
fn a_directory_inside_a_checkout_is_not_that_checkouts_root() {
    let checkout = tempfile::tempdir().expect("a directory");
    std::fs::create_dir(checkout.path().join(".git")).expect("a git directory");
    let inside = checkout.path().join("inside");
    std::fs::create_dir(&inside).expect("a directory inside the checkout");

    let Err(NoCheckoutRoot::HoldsNoGit { directory }) = WorktreeRoot::at(&inside) else {
        panic!("a directory holding no .git of its own is no checkout's root");
    };

    assert_eq!(directory, inside);
}
