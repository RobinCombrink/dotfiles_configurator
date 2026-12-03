use super::*;
use crate::seeders::{answered, invocation, non_zero_exit_code, word};
use seeding::a_file_name;

#[test]
fn the_directory_git_names_on_its_own_line_is_the_common_directory() {
    let mut seeding = seeding::seeding!();
    let named = std::env::temp_dir()
        .join(a_file_name(&mut seeding))
        .join(".git");
    let said = format!("{}\n", named.display());

    let located = located_by(answered(&invocation(&mut seeding), 0, said.as_bytes(), b""));

    assert_eq!(
        located
            .map(|common| common.as_path().to_path_buf())
            .map_err(|unlocated| unlocated.to_string()),
        Ok(named)
    );
}

#[test]
fn an_answer_that_exited_non_zero_is_refused_by_git() {
    let mut seeding = seeding::seeding!();
    let code = non_zero_exit_code(&mut seeding);
    let said = format!("{}\n", word(&mut seeding));

    let located = located_by(answered(
        &invocation(&mut seeding),
        code,
        said.as_bytes(),
        b"",
    ));

    let Err(Unlocated::Refused(_)) = located else {
        panic!("expected git to refuse, got {located:?}");
    };
}

#[test]
fn an_answer_in_bytes_that_are_not_text_locates_no_directory() {
    let mut seeding = seeding::seeding!();
    let mut said = word(&mut seeding).into_bytes();
    said.push(0xff);

    let located = located_by(answered(&invocation(&mut seeding), 0, &said, b""));

    let Err(Unlocated::NotText(_)) = located else {
        panic!("expected bytes that are not text, got {located:?}");
    };
}

#[test]
fn a_linked_worktree_shares_its_repository_s_common_directory() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let required = |directory: &Path, arguments: &[&str]| {
        git_in(directory, arguments)
            .expect("git is on PATH")
            .required()
            .expect("git agrees");
    };
    required(repository.path(), &["init", "--quiet"]);
    required(
        repository.path(),
        &[
            "-c",
            "user.name=Alice",
            "-c",
            "user.email=alice@example.com",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "first",
        ],
    );
    let linked = repository.path().join("linked");
    required(
        repository.path(),
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            &linked.to_string_lossy(),
        ],
    );

    let from_the_main_checkout =
        git_common_directory(repository.path()).expect("the main checkout's common directory");
    let from_the_linked_worktree =
        git_common_directory(&linked).expect("the linked worktree's common directory");

    assert_eq!(from_the_linked_worktree, from_the_main_checkout);
    assert_eq!(
        std::fs::canonicalize(from_the_main_checkout.as_path()).expect("a real directory"),
        std::fs::canonicalize(repository.path().join(".git")).expect("a real directory")
    );
}
