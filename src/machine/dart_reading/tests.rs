use {
    super::*,
    git_reading::{Fault, Reading},
};

const FINDINGS: &str = "https://example.invalid/findings.git";

fn mirrors(copies: Vec<(&str, Result<Option<&str>, Unreadable>)>) -> DartMirrors {
    DartMirrors::of(
        PathBuf::from("cache"),
        copies
            .into_iter()
            .map(|(mirror, url)| (PathBuf::from(mirror), url.map(|url| url.map(Into::into)))),
    )
}

fn unreadable(mirror: &str) -> Unreadable {
    Unreadable {
        reading: Reading::Repository {
            holding: PathBuf::from(mirror),
        },
        fault: Fault::OwnedByAnotherUser,
    }
}

#[test]
fn a_repository_copied_once_is_answered_by_its_url() {
    let mirrors = mirrors(vec![
        (
            "another-0a",
            Ok(Some("https://example.invalid/another.git")),
        ),
        ("findings-1b", Ok(Some(FINDINGS))),
        ("nameless-2c", Ok(None)),
        ("broken-3d", Err(unreadable("broken-3d"))),
    ]);

    assert_eq!(
        mirrors.copy_of(&FINDINGS.into()).unwrap(),
        Some(Path::new("findings-1b"))
    );
}

#[test]
fn a_repository_copied_nowhere_is_absent_when_every_copy_was_read() {
    let mirrors = mirrors(vec![(
        "another-0a",
        Ok(Some("https://example.invalid/another.git")),
    )]);

    assert_eq!(mirrors.copy_of(&FINDINGS.into()).unwrap(), None);
}

#[test]
fn a_repository_copied_nowhere_is_unreadable_naming_the_first_copy_that_was_not_read() {
    let mirrors = mirrors(vec![
        ("broken-0a", Err(unreadable("broken-0a"))),
        ("broken-1b", Err(unreadable("broken-1b"))),
    ]);

    let Err(DartReadFailure::MirrorUnread(UnreadMirror { mirror, .. })) =
        mirrors.copy_of(&FINDINGS.into())
    else {
        panic!("{mirrors:?}");
    };
    assert_eq!(mirror, Path::new("broken-0a"));
}

#[test]
fn a_repository_copied_twice_is_refused_counting_the_copies() {
    let mirrors = mirrors(vec![
        ("findings-0a", Ok(Some(FINDINGS))),
        ("findings-1b", Ok(Some(FINDINGS))),
    ]);

    let Err(DartReadFailure::SeveralMirrors { count, url, .. }) = mirrors.copy_of(&FINDINGS.into())
    else {
        panic!("{mirrors:?}");
    };
    assert_eq!((count, url), (2, FINDINGS.into()));
}
