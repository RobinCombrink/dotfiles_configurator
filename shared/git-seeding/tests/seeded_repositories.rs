use git_seeding::{
    DEFAULT_BRANCH, a_commit, a_committed_repository, a_repository,
    a_repository_cloned_from_a_bare_origin, git, word,
};
use seeding::a_file_name;
use seeding::rand::RngExt;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn a_repository_starts_on_the_default_branch() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);

    assert_eq!(
        git(repository.path(), &["symbolic-ref", "--short", "HEAD"]),
        DEFAULT_BRANCH
    );
}

#[test]
fn a_commit_carries_the_message_it_was_titled_with() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let title = format!("feat: {}", word(&mut seeding));

    let commit = a_commit(&mut seeding)
        .titled(&title)
        .made_in(repository.path());

    assert_eq!(
        git(
            repository.path(),
            &["log", "-1", "--format=%s", commit.as_str()]
        ),
        title
    );
}

#[test]
fn a_commit_holding_a_file_records_the_contents_it_was_given() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let file = format!(
        "{}/{}.md",
        a_file_name(&mut seeding),
        a_file_name(&mut seeding)
    );
    let contents = word(&mut seeding);

    let commit = a_commit(&mut seeding)
        .holding(&file, &contents)
        .made_in(repository.path());

    assert_eq!(
        git(repository.path(), &["show", &format!("{commit}:{file}")]),
        contents
    );
}

#[test]
fn a_commit_touching_a_file_changes_that_file() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let file = format!("{}.rs", a_file_name(&mut seeding));

    let commit = a_commit(&mut seeding)
        .touching(&file)
        .made_in(repository.path());

    assert_eq!(
        git(
            repository.path(),
            &["show", "--name-only", "--format=", commit.as_str()]
        ),
        file
    );
}

#[test]
fn an_empty_commit_changes_no_file() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);

    let commit = a_commit(&mut seeding).empty().made_in(repository.path());

    assert_eq!(
        git(
            repository.path(),
            &["show", "--name-only", "--format=", commit.as_str()]
        ),
        ""
    );
}

#[test]
fn a_commit_moves_the_head_of_the_checkout_it_was_made_in() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    let before = git(repository.path(), &["rev-parse", "HEAD"]);

    let commit = a_commit(&mut seeding).made_in(repository.path());

    assert_eq!(
        git(repository.path(), &["rev-parse", "HEAD~1", "HEAD"]),
        format!("{before}\n{commit}")
    );
}

#[test]
fn an_amending_commit_replaces_the_head_rather_than_following_it() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    a_commit(&mut seeding).made_in(repository.path());

    a_commit(&mut seeding).amending().made_in(repository.path());

    assert_eq!(
        git(repository.path(), &["rev-list", "--count", "HEAD"]),
        "2"
    );
}

#[test]
fn a_commit_made_at_a_moment_is_authored_and_committed_at_that_moment() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    let seconds: u64 = seeding.random_range(1_000_000_000..2_000_000_000);

    let commit = a_commit(&mut seeding)
        .made_at(UNIX_EPOCH + Duration::from_secs(seconds))
        .made_in(repository.path());

    assert_eq!(
        git(
            repository.path(),
            &["log", "-1", "--format=%at %ct", commit.as_str()]
        ),
        format!("{seconds} {seconds}")
    );
}

#[test]
fn a_clone_holds_what_its_origins_default_branch_holds() {
    let mut seeding = seeding::seeding!();
    let cloned = a_repository_cloned_from_a_bare_origin(&mut seeding);

    assert_eq!(
        git(cloned.origin(), &["rev-parse", DEFAULT_BRANCH]),
        git(cloned.path(), &["rev-parse", "HEAD"])
    );
}

#[test]
fn a_clone_knows_its_origins_default_branch() {
    let mut seeding = seeding::seeding!();
    let cloned = a_repository_cloned_from_a_bare_origin(&mut seeding);

    assert_eq!(
        git(
            cloned.path(),
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]
        ),
        format!("origin/{DEFAULT_BRANCH}")
    );
}
