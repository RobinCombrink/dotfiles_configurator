use child_answer::git_environment::git_in;

fn a_fresh_repository() -> tempfile::TempDir {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let initialised = git_in(repository.path(), &["init", "--quiet"]).expect("git is on PATH");
    assert!(initialised.succeeded(), "{}", initialised.complaint());
    repository
}

#[test]
fn git_answers_for_the_directory_it_was_asked_in() {
    let repository = a_fresh_repository();
    let elsewhere = tempfile::tempdir().expect("a temporary directory");
    let outside =
        git_in(elsewhere.path(), &["rev-parse", "--is-inside-work-tree"]).expect("git is on PATH");

    let inside =
        git_in(repository.path(), &["rev-parse", "--is-inside-work-tree"]).expect("git is on PATH");

    assert_eq!(
        (inside.said().expect("text").trim(), outside.succeeded()),
        ("true", false)
    );
}

#[test]
fn a_probe_that_finds_nothing_answers_with_its_status_rather_than_failing_to_be_asked() {
    let repository = a_fresh_repository();

    let probed = git_in(
        repository.path(),
        &["cat-file", "-e", "0123456789012345678901234567890123456789"],
    );

    assert_eq!(
        probed
            .map(|answered| answered.status.code())
            .map_err(|refused| refused.to_string()),
        Ok(Some(1))
    );
}

#[test]
fn a_directory_that_does_not_exist_is_refused_by_git_rather_than_failing_to_be_asked() {
    let parent = tempfile::tempdir().expect("a temporary directory");

    let answered = git_in(&parent.path().join("absent"), &["status"]);

    assert_eq!(
        answered
            .map(|answered| answered.succeeded())
            .map_err(|refused| refused.to_string()),
        Ok(false)
    );
}
