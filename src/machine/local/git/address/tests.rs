use {super::*, configuration::RepositoryName, github_owner::Owner};

fn notes() -> GitHubRepository {
    GitHubRepository {
        owner: Owner::try_from("Alice").expect("an owner"),
        repository: RepositoryName::from("notes"),
    }
}

fn parsed(url: &str) -> Url {
    gix::url::parse(url).expect("a URL")
}

#[test]
fn every_spelling_of_the_declared_repository_over_https_names_it() {
    for spelled in [
        "https://github.com/Alice/notes",
        "https://github.com/Alice/notes.git",
        "https://github.com/Alice/notes/",
        "https://GitHub.com/alice/Notes",
        "https://github.com:443/Alice/notes",
        "https://alice@github.com/Alice/notes",
    ] {
        assert!(names(&parsed(spelled), &notes()), "{spelled}");
    }
}

#[test]
fn a_fork_another_host_and_an_ssh_address_do_not_name_it() {
    for spelled in [
        "https://github.com/Mallory/notes",
        "https://github.com/Alice/notes-old",
        "https://github.com/Alice/notes/wiki",
        "https://gitlab.com/Alice/notes",
        "https://github.com.example/Alice/notes",
        "https://github.com:8443/Alice/notes",
        "http://github.com/Alice/notes",
        "git@github.com:Alice/notes.git",
        "ssh://git@github.com/Alice/notes",
        "git://github.com/Alice/notes",
        "file:///srv/Alice/notes",
    ] {
        assert!(!names(&parsed(spelled), &notes()), "{spelled}");
    }
}

#[test]
fn an_address_is_shown_without_the_credentials_written_in_it() {
    for (written, shown) in [
        (
            "https://alice:hunter2@github.com/Mallory/notes",
            "https://github.com/Mallory/notes",
        ),
        (
            "https://a-token@github.com/Mallory/notes",
            "https://github.com/Mallory/notes",
        ),
        (
            "ssh://git:hunter2@github.com/Alice/notes",
            "ssh://git@github.com/Alice/notes",
        ),
        (
            "git@github.com:Alice/notes.git",
            "git@github.com:Alice/notes.git",
        ),
    ] {
        assert_eq!(without_credentials(&parsed(written)).to_string(), shown);
    }
}
