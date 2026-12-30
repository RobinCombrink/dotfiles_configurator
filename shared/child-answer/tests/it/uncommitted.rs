#![cfg(not(windows))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use child_answer::git_environment::git_in;
use child_answer::uncommitted::uncommitted_in;

fn git(directory: &Path, arguments: &[&str]) {
    git_in(directory, arguments)
        .expect("git is on PATH")
        .required()
        .expect("git answers");
}

#[test]
fn an_edited_path_git_would_unquote_from_a_line_is_listed_rather_than_unread() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let root = repository.path();
    let names = ["\"notes.txt", "a\nb.txt", "ends\r", "plain.txt"];
    git(root, &["init", "--quiet", "--initial-branch=main"]);
    for name in names {
        std::fs::write(root.join(name), "first\n").expect("a committed file");
    }
    git(root, &["add", "--all"]);
    git(
        root,
        &[
            "-c",
            "user.name=Alice",
            "-c",
            "user.email=alice@example.com",
            "commit",
            "--quiet",
            "-m",
            "chore: seed",
        ],
    );
    for name in names {
        std::fs::write(root.join(name), "first\nsecond\n").expect("an edited file");
    }

    let listed: BTreeSet<PathBuf> = uncommitted_in(root)
        .expect("the uncommitted changes are read")
        .iter()
        .map(|change| change.path().to_path_buf())
        .collect();

    assert_eq!(listed, names.into_iter().map(PathBuf::from).collect());
}
