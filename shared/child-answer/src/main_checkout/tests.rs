use super::*;
use crate::seeders::{answered, invocation};
use seeding::a_file_name;

fn required(directory: &Path, arguments: &[&str]) {
    git_in(directory, arguments)
        .expect("git is on PATH")
        .required()
        .expect("git agrees");
}

fn a_committed_repository() -> tempfile::TempDir {
    let repository = tempfile::tempdir().expect("a temporary directory");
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
    repository
}

fn worktrees_of(checkout: &Path) -> PathBuf {
    dunce::canonicalize(checkout)
        .expect("a real checkout")
        .join(".claude")
        .join("worktrees")
}

#[test]
fn a_main_checkout_keeps_its_worktrees_inside_itself() {
    let repository = a_committed_repository();

    let main = MainCheckout::of(repository.path()).expect("the main checkout");

    assert_eq!(main.worktrees(), worktrees_of(repository.path()));
}

#[test]
fn a_linked_worktree_resolves_to_the_main_checkout_of_its_repository() {
    let repository = a_committed_repository();
    let elsewhere = tempfile::tempdir().expect("a temporary directory");
    let linked = elsewhere.path().join("linked");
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

    let from_the_linked_worktree = MainCheckout::of(&linked).expect("the main checkout");

    assert_eq!(
        from_the_linked_worktree,
        MainCheckout::of(repository.path()).expect("the main checkout")
    );
    assert_eq!(
        from_the_linked_worktree.worktrees(),
        worktrees_of(repository.path())
    );
}

#[test]
fn a_bare_repository_has_no_main_checkout() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    required(repository.path(), &["init", "--quiet", "--bare"]);

    let resolved = MainCheckout::of(repository.path());

    let Err(NoMainCheckout::Bare { .. }) = resolved else {
        panic!("expected a bare repository to be refused, got {resolved:?}");
    };
}

#[test]
fn a_path_in_no_repository_is_refused_by_git() {
    let outside = tempfile::tempdir().expect("a temporary directory");

    let resolved = MainCheckout::of(outside.path());

    let Err(NoMainCheckout::Unlocated(Unlocated::Refused(_))) = resolved else {
        panic!("expected git to refuse a path in no repository, got {resolved:?}");
    };
}

#[test]
fn a_listing_whose_first_stanza_does_not_read_names_no_main_checkout() {
    let mut seeding = seeding::seeding!();
    let first = PathBuf::from(a_file_name(&mut seeding));
    let second = PathBuf::from(a_file_name(&mut seeding));
    let said = format!(
        "worktree {}\n\nworktree {}\nHEAD {}\ndetached\n",
        first.display(),
        second.display(),
        "1".repeat(40)
    );

    let listed = listed_by(
        &first,
        answered(&invocation(&mut seeding), 0, said.as_bytes(), b""),
    );

    let Err(NoMainCheckout::Unlisted { .. }) = listed else {
        panic!("expected no main checkout, got {listed:?}");
    };
}

#[test]
fn a_listing_naming_no_worktree_names_no_main_checkout() {
    let mut seeding = seeding::seeding!();
    let asked = PathBuf::from(a_file_name(&mut seeding));

    let listed = listed_by(&asked, answered(&invocation(&mut seeding), 0, b"", b""));

    let Err(NoMainCheckout::Unlisted { .. }) = listed else {
        panic!("expected no main checkout, got {listed:?}");
    };
}
