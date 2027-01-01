use {
    crate::declarations::{
        Reporting, assert_says_each_cause_once, named_repository, no_credential,
        no_git_configuration,
    },
    clock::{Clock, Deadline, SystemClock},
    configuration::{CloneDepth, GitHubRepository},
    dotfiles_configurator::{
        machine::{
            WriteMachine,
            clone_fetching::{FetchFailure, FetchFailureCause, FetchOutcome},
            local::{
                LocalMachine, clone,
                git::{
                    self, Allowance, CloneFailure, CloneHistory, DeclaredClone, GitConfiguration,
                    NewClone, TrackedBranch, UnreadToken,
                },
                workspace,
            },
        },
        reporting::RunKind,
    },
    estates::{Account, ReadAnswer, TokenRefused},
    git_names::Commit,
    git_seeding::{a_commit, a_repository, addressed_on_github, file_url_of, git, head_of},
    gix::progress::Discard,
    seeding::Seeding,
    std::{
        fs,
        io::{self, ErrorKind, Read, Write},
        net::{TcpListener, TcpStream},
        num::NonZeroU32,
        path::Path,
        sync::mpsc,
        thread,
        time::Duration,
    },
    tempfile::TempDir,
};

const NOTES: &str = "Alice/notes";
const TRACKED: &str = "tracked.txt";
const UPSTREAM: &str = "refs/remotes/origin/main";
const HALF_AN_ADVERTISEMENT: &str = "HTTP/1.1 200 OK\r\n\
    content-type: application/x-git-upload-pack-advertisement\r\n\
    content-length: 1000\r\n\r\n001e# service=git-upload-pack\n0000";
const UNAUTHORIZED: &str = "HTTP/1.1 401 Unauthorized\r\n\
    www-authenticate: Basic realm=\"notes\"\r\ncontent-length: 0\r\n\r\n";
const UNAVAILABLE: &str = "HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n";

struct Cloned {
    origin: TempDir,
    clone: TempDir,
}

impl Cloned {
    fn from_an_origin_of(seeding: &mut Seeding, commits: usize, history: CloneHistory) -> Self {
        let origin = a_repository(seeding);
        for nth in 0..commits {
            a_commit(seeding)
                .holding(TRACKED, &format!("commit {nth}\n"))
                .made_in(origin.path());
        }
        Self::of(origin, history)
    }

    fn of(origin: TempDir, history: CloneHistory) -> Self {
        let clone = tempfile::tempdir().expect("a directory for the clone");
        git::clone(
            NewClone {
                url: &file_url_of(origin.path()),
                directory: clone.path(),
                history,
            },
            &no_git_configuration(),
            &no_credential(),
            Discard,
        )
        .expect("the origin can be cloned");
        addressed_on_github(clone.path(), origin.path(), NOTES);
        Self { origin, clone }
    }

    fn path(&self) -> &Path {
        self.clone.path()
    }

    fn tip(&self) -> String {
        git(self.path(), &["rev-parse", UPSTREAM])
    }

    fn names(&self, reference: &str) -> bool {
        !git(self.path(), &["for-each-ref", reference]).is_empty()
    }

    fn tracking(&self, address: &str) {
        git(self.path(), &["remote", "set-url", "origin", address]);
    }
}

fn one_commit_deep() -> CloneHistory {
    CloneHistory::Commits(CloneDepth::from(NonZeroU32::MIN))
}

fn notes() -> GitHubRepository {
    named_repository(NOTES)
}

fn left(left: Duration) -> Deadline {
    Deadline::after(SystemClock.instant(), left)
}

async fn fetched_before(clone: &Path, deadline: Deadline) -> Option<FetchOutcome> {
    let home = tempfile::tempdir().expect("a home directory");
    let reporting = Reporting::opening(RunKind::Apply);
    let machine = LocalMachine::new(
        reporting.report(),
        home.path().to_path_buf(),
        home.path().join("tools"),
    )
    .expect("a machine");
    machine
        .fetch_tracked_branch(clone, &notes(), &ReadAnswer::Anonymous, deadline)
        .await
}

async fn fetched(clone: &Path) -> Option<FetchOutcome> {
    fetched_before(clone, left(Duration::from_secs(60))).await
}

fn unfetched(outcome: Option<FetchOutcome>) -> FetchFailure {
    match outcome {
        Some(FetchOutcome::Unfetched(failure)) => failure,
        Some(FetchOutcome::Fetched) | None => panic!("the clone was not left unfetched"),
    }
}

fn an_origin_holding_a_workspace(seeding: &mut Seeding) -> TempDir {
    let origin = a_repository(seeding);
    for (path, contents) in [
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"alpha\"]\n",
        ),
        (
            "Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
        ),
        (
            "alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("alpha/src/main.rs", "fn main() {}\n"),
        (TRACKED, "as committed\n"),
    ] {
        fs::create_dir_all(
            origin
                .path()
                .join(path)
                .parent()
                .expect("a folder above the file"),
        )
        .expect("a folder");
        a_commit(seeding)
            .holding(path, contents)
            .made_in(origin.path());
    }
    origin
}

fn revision_read_in(clone: &Path) -> Commit {
    workspace::read(
        clone,
        &clone.join("no-cargo-home"),
        Reporting::opening(RunKind::Plan).report(),
    )
    .expect("the workspace can be read")
    .expect("the workspace is cloned")
    .revision
}

#[tokio::test]
async fn a_fetch_moves_the_tracked_branchs_remote_tracking_ref_and_nothing_else() {
    let mut seeding = seeding::seeding!();
    let origin = an_origin_holding_a_workspace(&mut seeding);
    let cloned = Cloned::of(origin, CloneHistory::Whole);
    let held = head_of(cloned.path());
    fs::write(cloned.path().join(TRACKED), "as Alice edits it\n").expect("a writable clone");
    let gained = a_commit(&mut seeding)
        .holding("alpha/src/main.rs", "fn main() { println!(); }\n")
        .made_in(cloned.origin.path());
    git(cloned.origin.path(), &["branch", "other"]);
    git(cloned.origin.path(), &["tag", "v1"]);

    let outcome = fetched(cloned.path()).await;

    assert!(
        matches!(outcome, Some(FetchOutcome::Fetched)),
        "{outcome:?}"
    );
    assert_eq!(cloned.tip(), gained.to_string());
    assert!(!cloned.names("refs/remotes/origin/other"));
    assert!(!cloned.names("refs/tags/v1"));
    assert_eq!(head_of(cloned.path()), held);
    assert_eq!(
        git(cloned.path(), &["symbolic-ref", "HEAD"]),
        "refs/heads/main"
    );
    assert_eq!(
        fs::read_to_string(cloned.path().join(TRACKED)).expect("the edited file"),
        "as Alice edits it\n"
    );
    assert_eq!(revision_read_in(cloned.path()), gained);
}

#[tokio::test]
async fn a_fetch_follows_a_remote_whose_history_was_rewritten() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 2, CloneHistory::Whole);
    let rewritten = a_commit(&mut seeding)
        .holding(TRACKED, "rewritten\n")
        .amending()
        .made_in(cloned.origin.path());

    let outcome = fetched(cloned.path()).await;

    assert!(
        matches!(outcome, Some(FetchOutcome::Fetched)),
        "{outcome:?}"
    );
    assert_eq!(cloned.tip(), rewritten.to_string());
}

#[tokio::test]
async fn a_fetch_leaves_a_shallow_clone_shallow() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 3, one_commit_deep());
    let gained = a_commit(&mut seeding)
        .holding(TRACKED, "gained\n")
        .made_in(cloned.origin.path());

    let outcome = fetched(cloned.path()).await;

    assert!(
        matches!(outcome, Some(FetchOutcome::Fetched)),
        "{outcome:?}"
    );
    assert_eq!(cloned.tip(), gained.to_string());
    assert!(clone::is_shallow(cloned.path()).expect("the clone can be read"));
}

#[tokio::test]
async fn a_fetch_that_finds_nothing_new_leaves_no_pack_kept_from_git() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 1, CloneHistory::Whole);

    for _ in 0..2 {
        let outcome = fetched(cloned.path()).await;
        assert!(
            matches!(outcome, Some(FetchOutcome::Fetched)),
            "{outcome:?}"
        );
    }

    let packs = cloned.path().join(".git").join("objects").join("pack");
    let kept = fs::read_dir(packs)
        .expect("the packs of the clone")
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|end| end == "keep"))
        .count();
    assert_eq!(kept, 0);
}

#[tokio::test]
async fn a_clone_that_is_absent_or_tracks_no_branch_answers_no_outcome() {
    let mut seeding = seeding::seeding!();
    let nowhere = tempfile::tempdir().expect("a directory");
    let cloned = Cloned::from_an_origin_of(&mut seeding, 1, CloneHistory::Whole);
    git(cloned.path(), &["branch", "--unset-upstream"]);

    assert!(fetched(&nowhere.path().join("notes")).await.is_none());
    assert!(fetched(cloned.path()).await.is_none());
}

const HELD_OPEN_AT_MOST: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
enum Ended {
    ByTheClient,
    HeldOpenTooLong,
}

fn ended(mut connection: TcpStream) -> Ended {
    match io::copy(&mut connection, &mut io::sink()) {
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
            Ended::HeldOpenTooLong
        }
        Ok(_) | Err(_) => Ended::ByTheClient,
    }
}

struct SilentServer {
    address: String,
    ended: mpsc::Receiver<Ended>,
}

impl SilentServer {
    fn going_silent_after(answered: impl Into<String>) -> Self {
        let answered = answered.into();
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!(
            "http://{}/{NOTES}.git",
            listener.local_addr().expect("the port's address")
        );
        let (ending, how_it_ended) = mpsc::channel();
        thread::spawn(move || {
            let (mut connection, _) = listener.accept().expect("a connection");
            connection
                .set_read_timeout(Some(HELD_OPEN_AT_MOST))
                .expect("a connection that can be timed");
            if !answered.is_empty() {
                let _ = connection.read(&mut [0_u8; 4096]);
                let _ = connection.write_all(answered.as_bytes());
            }
            let _ = ending.send(ended(connection));
        });
        Self {
            address,
            ended: how_it_ended,
        }
    }

    fn standing_in_for_the_origin_of(&self, cloned: &Cloned) {
        let declared = git(cloned.path(), &["config", "remote.origin.url"]);
        git(
            cloned.path(),
            &[
                "config",
                "--unset",
                &format!("url.{}.insteadOf", file_url_of(cloned.origin.path())),
            ],
        );
        git(
            cloned.path(),
            &[
                "config",
                &format!("url.{}.insteadOf", self.address),
                &declared,
            ],
        );
    }
}

#[tokio::test]
async fn a_remote_that_never_answers_is_left_when_the_deadline_passes() {
    let mut seeding = seeding::seeding!();
    for answered in ["", HALF_AN_ADVERTISEMENT] {
        let cloned = Cloned::from_an_origin_of(&mut seeding, 1, CloneHistory::Whole);
        let server = SilentServer::going_silent_after(answered);
        server.standing_in_for_the_origin_of(&cloned);
        let before = cloned.tip();

        let failure = unfetched(fetched_before(cloned.path(), left(Duration::from_secs(1))).await);

        assert!(
            matches!(failure.cause, FetchFailureCause::Deadline),
            "{failure}"
        );
        assert_eq!(server.ended.recv(), Ok(Ended::ByTheClient));
        assert_eq!(cloned.tip(), before);
    }
}

#[tokio::test]
async fn a_remote_refusing_an_anonymous_read_is_told_apart_from_one_that_fails() {
    let mut seeding = seeding::seeding!();
    for (answered, is_refused) in [(UNAUTHORIZED, true), (UNAVAILABLE, false)] {
        let cloned = Cloned::from_an_origin_of(&mut seeding, 1, CloneHistory::Whole);
        SilentServer::going_silent_after(answered).standing_in_for_the_origin_of(&cloned);

        let failure = unfetched(fetched(cloned.path()).await);

        assert_says_each_cause_once(&failure);
        match failure.cause {
            FetchFailureCause::RefusedCredential { account: None } => assert!(is_refused),
            FetchFailureCause::Gix(_) => assert!(!is_refused, "{failure}"),
            other => panic!("{other:?}"),
        }
    }
}

fn redirecting_to(address: &str) -> String {
    format!(
        "HTTP/1.1 301 Moved Permanently\r\n\
         location: {address}/info/refs?service=git-upload-pack\r\ncontent-length: 0\r\n\r\n"
    )
}

#[tokio::test]
async fn a_repository_that_moved_is_unfetched_and_its_new_address_is_never_asked() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 1, CloneHistory::Whole);
    let moved_to = TcpListener::bind("127.0.0.1:0").expect("a port");
    moved_to
        .set_nonblocking(true)
        .expect("a listener that can be asked who came");
    let new_address = format!(
        "http://{}/Alice/journal.git",
        moved_to.local_addr().expect("the port's address")
    );
    SilentServer::going_silent_after(redirecting_to(&new_address))
        .standing_in_for_the_origin_of(&cloned);
    let before = cloned.tip();

    let failure = unfetched(fetched(cloned.path()).await);

    assert!(
        matches!(failure.cause, FetchFailureCause::Moved),
        "{failure:?}"
    );
    assert_says_each_cause_once(&failure);
    let came = moved_to.accept().expect_err("the new address is not asked");
    assert_eq!(came.kind(), ErrorKind::WouldBlock);
    assert_eq!(cloned.tip(), before);
}

fn a_moved_repository() -> (SilentServer, SilentServer) {
    let moved_to = SilentServer::going_silent_after(UNAVAILABLE);
    let asked_first = SilentServer::going_silent_after(redirecting_to(&moved_to.address));
    (asked_first, moved_to)
}

fn was_asked(server: &SilentServer) -> bool {
    server.ended.recv_timeout(HELD_OPEN_AT_MOST).is_ok()
}

#[test]
fn a_clone_and_a_deepen_follow_a_repository_that_moved() {
    let mut seeding = seeding::seeding!();
    let clones = tempfile::tempdir().expect("a directory for the clone");
    let (asked_first, moved_to) = a_moved_repository();

    cloned_from(
        &asked_first.address,
        &clones.path().join("notes"),
        &no_git_configuration(),
    )
    .expect_err("the new address is unavailable");

    assert!(was_asked(&moved_to));

    let cloned = Cloned::from_an_origin_of(&mut seeding, 2, one_commit_deep());
    let (asked_first, moved_to) = a_moved_repository();
    asked_first.standing_in_for_the_origin_of(&cloned);

    deepened(&cloned).expect_err("the new address is unavailable");

    assert!(was_asked(&moved_to));
}

fn cloned_from(
    url: &str,
    directory: &Path,
    configuration: &GitConfiguration,
) -> Result<(), CloneFailure> {
    git::clone(
        NewClone {
            url,
            directory,
            history: CloneHistory::Whole,
        },
        configuration,
        &no_credential(),
        Discard,
    )
}

#[test]
fn a_credential_helper_the_machines_git_configuration_names_is_never_asked_for_a_clone() {
    let home = tempfile::tempdir().expect("a home directory");
    let asked = home.path().join("asked");
    let configuration = home.path().join(".gitconfig");
    fs::write(
        &configuration,
        format!(
            "[core]\nautocrlf = true\n[credential]\nhelper = \"!echo asked > '{}'\"\n",
            asked.display().to_string().replace('\\', "/")
        ),
    )
    .expect("the home directory is writable");
    let server = SilentServer::going_silent_after(UNAUTHORIZED);

    cloned_from(
        &server.address,
        &home.path().join("notes"),
        &GitConfiguration::kept_in(home.path(), configuration),
    )
    .expect_err("the server answers only an account");

    assert!(!asked.exists(), "the helper was asked");
}

#[tokio::test]
async fn a_fetch_whose_turn_comes_after_the_deadline_asks_nothing() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 1, CloneHistory::Whole);
    let before = cloned.tip();
    a_commit(&mut seeding).made_in(cloned.origin.path());

    let failure = unfetched(fetched_before(cloned.path(), left(Duration::ZERO)).await);

    assert!(
        matches!(failure.cause, FetchFailureCause::Deadline),
        "{failure}"
    );
    assert_eq!(cloned.tip(), before);
}

#[test]
fn a_clone_tracking_another_address_is_neither_fetched_nor_deepened_and_no_token_is_read() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 2, one_commit_deep());
    let repository = notes();
    let declared = DeclaredClone {
        directory: cloned.path(),
        repository: &repository,
    };
    let before = cloned.tip();

    for address in [
        "https://github.com/Mallory/notes",
        "https://gitlab.com/Alice/notes",
        "git@github.com:Alice/notes.git",
        "http://github.com/Alice/notes",
    ] {
        cloned.tracking(address);
        let tracked = TrackedBranch::of(cloned.path())
            .expect("the clone can be read")
            .expect("the clone tracks a branch");

        let fetched = git::fetch(
            declared,
            &tracked,
            &Allowance::until(left(Duration::from_secs(60))),
            || panic!("a token was read for {address}"),
            Discard,
        );
        let deepened = git::deepen(
            declared,
            || panic!("a token was read for {address}"),
            Discard,
        );

        for failure in [
            unfetched(Some(fetched)),
            deepened.expect_err("the clone is not deepened"),
        ] {
            assert!(
                matches!(failure.cause, FetchFailureCause::OtherAddress),
                "{failure}"
            );
            assert!(failure.to_string().contains(address), "{failure}");
        }
        assert_eq!(cloned.tip(), before);
    }
}

fn deepened(cloned: &Cloned) -> Result<(), FetchFailure> {
    git::deepen(
        DeclaredClone {
            directory: cloned.path(),
            repository: &notes(),
        },
        || Ok(no_credential()),
        Discard,
    )
}

#[test]
fn a_shallow_clone_is_deepened_to_the_whole_history_of_every_branch() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(origin.path());
    git(origin.path(), &["switch", "--quiet", "--create", "feature"]);
    a_commit(&mut seeding).made_in(origin.path());
    a_commit(&mut seeding).made_in(origin.path());
    git(origin.path(), &["switch", "--quiet", "main"]);
    a_commit(&mut seeding).made_in(origin.path());
    let cloned = Cloned::of(origin, one_commit_deep());
    assert!(clone::is_shallow(cloned.path()).expect("the clone can be read"));

    deepened(&cloned).expect("the clone is deepened");

    let commits_of = |branch| git(cloned.path(), &["rev-list", "--count", branch]);
    assert_eq!(commits_of(UPSTREAM), "2");
    assert_eq!(commits_of("refs/remotes/origin/feature"), "3");
    assert!(!clone::is_shallow(cloned.path()).expect("the clone can be read"));
}

#[test]
fn a_clone_tracking_a_fork_never_fetched_is_not_deepened() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 2, one_commit_deep());
    let fork = "https://github.com/Mallory/notes";
    git(cloned.path(), &["remote", "add", "fork", fork]);
    git(cloned.path(), &["config", "branch.main.remote", "fork"]);

    let failure = deepened(&cloned).expect_err("the clone is not deepened");

    assert!(
        matches!(failure.cause, FetchFailureCause::OtherAddress),
        "{failure}"
    );
    assert!(failure.to_string().contains(fork), "{failure}");
    assert!(clone::is_shallow(cloned.path()).expect("the clone can be read"));
}

#[test]
fn a_clone_following_no_remote_is_deepened_from_its_origin() {
    let mut seeding = seeding::seeding!();
    for following_none in [
        ["branch", "--unset-upstream"].as_slice(),
        &["switch", "--quiet", "--detach"],
        &["config", "branch.main.remote", "."],
    ] {
        let cloned = Cloned::from_an_origin_of(&mut seeding, 2, one_commit_deep());
        git(cloned.path(), following_none);

        deepened(&cloned).expect("the clone is deepened");

        assert!(!clone::is_shallow(cloned.path()).expect("the clone can be read"));
    }
}

#[tokio::test]
async fn a_clone_whose_tracking_cannot_be_read_fails_to_deepen_and_answers_no_fetch() {
    let mut seeding = seeding::seeding!();
    let cloned = Cloned::from_an_origin_of(&mut seeding, 2, one_commit_deep());
    git(
        cloned.path(),
        &["config", "branch.main.merge", "refs/heads/not a branch"],
    );

    let failure = deepened(&cloned).expect_err("the clone is not deepened");

    assert!(
        matches!(failure.cause, FetchFailureCause::Gix(_)),
        "{failure}"
    );
    assert_eq!(failure.url, "https://github.com/Alice/notes");
    assert_says_each_cause_once(&failure);
    assert!(clone::is_shallow(cloned.path()).expect("the clone can be read"));
    assert!(fetched(cloned.path()).await.is_none());
}

#[test]
fn a_token_that_cannot_be_read_is_told_with_ghs_own_words_once() {
    let account = || Account::try_from("alice").expect("an account");
    let unread = || UnreadToken {
        account: account(),
        refused: TokenRefused::NoLogin {
            account: account(),
            complaint: "no oauth token found".to_owned(),
        },
    };
    let failure = FetchFailure {
        clone: "notes".into(),
        url: "https://github.com/Alice/notes".to_owned(),
        cause: FetchFailureCause::from(unread()),
    };

    assert_says_each_cause_once(&unread());
    assert_says_each_cause_once(&failure);
}
