use std::num::NonZeroU32;
use std::path::Path;

use child_answer::git_environment::git_in;
use child_answer::revision::{Unresolved, resolved};
use git_names::Revision;

fn git(directory: &Path, arguments: &[&str]) -> String {
    let answered = git_in(directory, arguments)
        .expect("git is on PATH")
        .required()
        .expect("git answers");
    answered.said().expect("text").trim().to_owned()
}

fn a_repository_holding_two_commits() -> tempfile::TempDir {
    let repository = tempfile::tempdir().expect("a temporary directory");
    git(
        repository.path(),
        &["init", "--quiet", "--initial-branch=main"],
    );
    for subject in ["chore: first", "chore: second"] {
        git(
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
                subject,
            ],
        );
    }
    repository
}

#[test]
fn an_ancestor_resolves_to_the_commit_git_names_for_it() {
    let repository = a_repository_holding_two_commits();
    let parent = Revision::Ancestor {
        of: Box::new(Revision::Head),
        generations: NonZeroU32::MIN,
    };

    let resolved = resolved(repository.path(), &parent).expect("HEAD~1 resolves");

    assert_eq!(
        resolved.as_str(),
        git(repository.path(), &["rev-parse", "HEAD~1"])
    );
}

#[test]
fn a_revision_naming_nothing_is_refused_by_git() {
    let repository = a_repository_holding_two_commits();
    let absent = Revision::Ancestor {
        of: Box::new(Revision::Head),
        generations: NonZeroU32::new(5).expect("five is not zero"),
    };

    let refused = resolved(repository.path(), &absent);

    let Err(Unresolved::Refused(_)) = refused else {
        panic!("expected git to refuse, got {refused:?}");
    };
}
