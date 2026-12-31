use {super::*, crate::test_support::content_github_could_send};

fn dotfiles() -> GitHubRepository {
    GitHubRepository {
        owner: github_owner::Owner::try_from("Alice").expect("an owner"),
        repository: configuration::RepositoryName::from("dotfiles"),
    }
}

fn item_reported_as(kind: &str, encoded: Option<&str>) -> Content {
    let document = content_github_could_send("configurations/configuration.json", kind, encoded);

    serde_json::from_value(document).expect("a content item the API could have sent")
}

#[test]
fn a_file_whose_content_the_response_carries_is_read_as_that_content() {
    let item = item_reported_as("file", Some("aGVsbG8="));

    assert_eq!(decoded_content_of(&item, &dotfiles()).unwrap(), "hello");
}

#[test]
fn a_file_whose_content_the_response_omits_is_refused_by_name_rather_than_dropped() {
    let item = item_reported_as("dir", None);

    let error = decoded_content_of(&item, &dotfiles()).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("configurations/configuration.json"),
        "expected the message to name the file it could not read, got: {error}"
    );
}

#[test]
fn a_repository_github_does_not_find_for_the_account_is_unreadable_to_it() {
    assert!(refuses_the_account(404, "Not Found"));
}

#[test]
fn a_repository_github_forbids_the_account_is_unreadable_to_it() {
    assert!(refuses_the_account(
        403,
        "Resource not accessible by integration"
    ));
}

#[test]
fn a_rate_limited_read_is_a_failure_to_ask_and_not_a_refusal() {
    assert!(!refuses_the_account(
        403,
        "API rate limit exceeded for user ID 1."
    ));
}

#[test]
fn a_server_failure_is_a_failure_to_ask_and_not_a_refusal() {
    assert!(!refuses_the_account(502, "Bad Gateway"));
}

#[test]
fn a_failure_to_ask_github_is_told_with_its_causes() {
    let failure = octocrab::Error::Other {
        source: Box::new(std::io::Error::other("the connection was reset")),
        backtrace: std::backtrace::Backtrace::disabled(),
    };

    let unread = head_unread_of(&failure);

    assert!(
        matches!(&unread, HeadUnread::Unasked(detail) if detail.contains("the connection was reset")),
        "{unread:?}"
    );
}
