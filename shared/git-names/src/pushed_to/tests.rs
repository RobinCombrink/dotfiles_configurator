use super::*;

#[test]
fn a_spelling_that_is_a_remote_name_names_that_remote() {
    assert_eq!(
        PushedTo::written("upstream"),
        PushedTo::Remote(RemoteName::try_from("upstream").expect("a remote name"))
    );
}

#[test]
fn a_spelling_with_a_scheme_is_a_url() {
    assert_eq!(
        PushedTo::written("file:///c/repositories/dotfiles.git"),
        PushedTo::Location(Location::Url(
            "file:///c/repositories/dotfiles.git".to_owned()
        ))
    );
}

#[test]
fn a_spelling_with_a_user_is_a_url() {
    assert_eq!(
        PushedTo::written("git@github.com:RobinCombrink/dotfiles.git"),
        PushedTo::Location(Location::Url(
            "git@github.com:RobinCombrink/dotfiles.git".to_owned()
        ))
    );
}

#[test]
fn a_spelling_with_a_user_is_a_url_even_where_it_could_name_a_remote() {
    assert_eq!(
        PushedTo::written("git@github.com:dotfiles.git"),
        PushedTo::Location(Location::Url("git@github.com:dotfiles.git".to_owned()))
    );
}

#[test]
fn a_spelling_that_is_neither_a_remote_name_nor_a_url_is_a_path() {
    assert_eq!(
        PushedTo::written("C:/repositories/dotfiles.git"),
        PushedTo::Location(Location::Path("C:/repositories/dotfiles.git".to_owned()))
    );
}

#[test]
fn an_empty_spelling_is_classified_rather_than_refused() {
    assert_eq!(
        PushedTo::written(""),
        PushedTo::Location(Location::Path(String::new()))
    );
}

#[test]
fn every_classification_hands_git_the_spelling_it_was_written_as() {
    for spelled in [
        "origin",
        "https://github.com/RobinCombrink/dotfiles",
        "../dotfiles.git",
    ] {
        assert_eq!(PushedTo::written(spelled).as_str(), spelled);
    }
}

#[test]
fn only_a_remote_names_a_remote() {
    assert_eq!(
        PushedTo::written("origin").remote(),
        Some(&RemoteName::origin())
    );
    assert_eq!(PushedTo::written("../dotfiles.git").remote(), None);
}

#[derive(Debug, PartialEq, Eq)]
enum Sorted {
    Remote,
    Url,
    Path,
}

fn sorted(spelled: &str) -> Sorted {
    match PushedTo::written(spelled) {
        PushedTo::Remote(_) => Sorted::Remote,
        PushedTo::Location(Location::Url(_)) => Sorted::Url,
        PushedTo::Location(Location::Path(_)) => Sorted::Path,
    }
}

#[test]
fn a_push_repository_is_sorted_as_git_sorts_it() {
    for (spelled, expected) in [
        ("origin", Sorted::Remote),
        ("upstream-2", Sorted::Remote),
        ("dotfiles.git", Sorted::Remote),
        ("https://github.com/RobinCombrink/dotfiles.git", Sorted::Url),
        (
            "ssh://git@github.com/RobinCombrink/dotfiles.git",
            Sorted::Url,
        ),
        ("file:///c/repositories/dotfiles.git", Sorted::Url),
        ("git@github.com:RobinCombrink/dotfiles.git", Sorted::Url),
        ("nohost.invalid:o/n", Sorted::Url),
        ("github.com:dotfiles.git", Sorted::Url),
        ("dir/sub:o/n", Sorted::Path),
        ("C:/x.git", Sorted::Path),
        ("C:\\x.git", Sorted::Path),
        ("C:\\repos\\x.git", Sorted::Path),
        ("c:x.git", Sorted::Path),
        ("../dotfiles.git", Sorted::Path),
        ("/c/repositories/dotfiles.git", Sorted::Path),
        ("repositories\\dotfiles.git", Sorted::Path),
        ("", Sorted::Path),
    ] {
        assert_eq!(sorted(spelled), expected, "{spelled:?}");
    }
}
