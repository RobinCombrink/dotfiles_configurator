use {super::*, crate::test_support::github_answering};

// 2027-01-02: what GitHub answered a request without an account about `cli/cli`, with every
// person, commit message and patch replaced.
const HEAD_COMMIT: &str = include_str!("tests/recordings/head_commit.json");
const FOLDER_LISTING: &str = include_str!("tests/recordings/folder_listing.json");
const FILE_CONTENTS: &str = include_str!("tests/recordings/file_contents.json");

const HEAD: &str = "dfdeb21ac541c614fa420a4ebff074904793255e";

fn gh_repository() -> GitHubRepository {
    GitHubRepository {
        owner: github_owner::Owner::try_from("cli").expect("an owner"),
        repository: configuration::RepositoryName::from("cli"),
    }
}

fn head() -> GitCommit {
    GitCommit::try_from(HEAD).expect("a full commit hash")
}

#[tokio::test]
async fn a_repositorys_head_is_the_commit_its_default_branch_is_at() {
    let github = github_answering("200 OK", HEAD_COMMIT.to_owned()).await;

    let at = head_commit(&gh_repository(), &github.client).await;

    assert_eq!(at.expect("the head is read"), head());
    assert_eq!(
        github.request_line.await.expect("one request"),
        "GET /repos/cli/cli/commits/HEAD HTTP/1.1"
    );
}

#[tokio::test]
async fn a_folder_is_listed_at_the_commit_asked_for_with_each_entrys_path_and_kind() {
    let github = github_answering("200 OK", FOLDER_LISTING.to_owned()).await;

    let listed = list_directory(&gh_repository(), "docs", &head(), &github.client)
        .await
        .expect("the folder is listed");

    let (folders, files): (Vec<_>, Vec<_>) = listed.iter().partition(|entry| entry.r#type == "dir");
    assert_eq!(
        folders
            .iter()
            .map(|entry| entry.path.as_str())
            .collect::<Vec<_>>(),
        ["docs/primer"]
    );
    assert_eq!(files.len(), 24);
    assert!(
        files
            .iter()
            .all(|entry| entry.r#type == "file" && entry.path.ends_with(".md")),
        "{files:?}"
    );
    assert_eq!(
        github.request_line.await.expect("one request"),
        format!("GET /repos/cli/cli/contents/docs?ref={HEAD} HTTP/1.1")
    );
}

#[tokio::test]
async fn a_file_is_read_at_the_commit_asked_for_as_the_text_it_holds() {
    let github = github_answering("200 OK", FILE_CONTENTS.to_owned()).await;

    let contents = get_file_contents(&gh_repository(), "LICENSE", &head(), &github.client)
        .await
        .expect("the file is read");

    let [Ok(text)] = contents.as_slice() else {
        panic!("one file was read as {contents:?}");
    };
    assert_eq!(text.len(), 1068);
    assert!(
        text.starts_with("MIT License\n\nCopyright (c) 2019 GitHub Inc.\n"),
        "{text}"
    );
    assert_eq!(
        github.request_line.await.expect("one request"),
        format!("GET /repos/cli/cli/contents/LICENSE?ref={HEAD} HTTP/1.1")
    );
}

#[tokio::test]
async fn a_file_whose_content_the_response_omits_is_refused_by_name_rather_than_dropped() {
    let github = github_answering("200 OK", FOLDER_LISTING.to_owned()).await;

    let contents = get_file_contents(&gh_repository(), "docs", &head(), &github.client)
        .await
        .expect("the listing is read");

    assert_eq!(contents.len(), 25);
    let refused: Vec<String> = contents
        .into_iter()
        .filter_map(|content| content.err().map(|refusal| refusal.to_string()))
        .collect();
    assert_eq!(refused.len(), 25);
    assert!(refused[0].contains("cli/cli/docs/README.md"), "{refused:?}");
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
