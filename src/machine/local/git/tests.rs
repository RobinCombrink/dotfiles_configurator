use {
    super::*,
    crate::machine::local::tests::link_to_a_directory,
    git_reading::{RepositoryFault, Why},
    gix::protocol::transport::{
        Protocol, Service,
        client::{TransportWithoutIO, blocking_io::Transport},
    },
    std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    },
};

const REFUSED: &str = "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
const UNAVAILABLE: &str =
    "HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
const MOVED: &str = "HTTP/1.1 301 Moved Permanently\r\n\
    location: /Alice/journal.git/info/refs?service=git-upload-pack\r\n\
    content-length: 0\r\nconnection: close\r\n\r\n";

fn branch(name: &str) -> BranchName {
    BranchName::try_from(name).expect("a branch name")
}

fn upstream() -> RefName {
    RefName::try_from("refs/remotes/origin/main").expect("a reference")
}

#[test]
fn a_branch_is_tracked_only_where_its_upstream_is_held() {
    let commit = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c"
        .try_into()
        .expect("a full commit");
    let tracked = Tracking::Tracked {
        branch: branch("main"),
        upstream: upstream(),
        commit,
    };
    let untracked = Tracking::Untracked(Why::NoUpstream {
        branch: branch("main"),
    });

    let told = [Some(tracked), Some(untracked), None]
        .map(|tracking| TrackedBranch::told_by(Ok(tracking)).expect("it was read"));

    assert_eq!(
        told,
        [
            Some(TrackedBranch {
                branch: branch("main"),
                upstream: upstream(),
            }),
            None,
            None,
        ]
    );
}

#[test]
fn a_clone_whose_tracking_cannot_be_read_passes_its_fault_on() {
    let fault = TrackedBranch::told_by(Err(Unreadable::Repository {
        holding: "notes".into(),
        fault: RepositoryFault::OwnedByAnotherUser,
    }))
    .expect_err("it was not read");

    let Unreadable::Repository {
        holding,
        fault: RepositoryFault::OwnedByAnotherUser,
    } = fault
    else {
        panic!("{fault:?}");
    };
    assert_eq!(holding, Path::new("notes"));
}

#[test]
fn a_folder_a_failed_clone_made_is_removed_whole_without_following_its_links() {
    let root = tempfile::tempdir().expect("a directory");
    let outside = root.path().join("outside");
    fs::create_dir(&outside).expect("a directory");
    fs::write(outside.join("kept.txt"), "kept").expect("a file");
    let clone_directory = root.path().join("clones").join("notes");
    let before = Before::of(&clone_directory);
    fs::create_dir_all(clone_directory.join(".git")).expect("a half-made clone");
    link_to_a_directory(&clone_directory.join("linked"), &outside);
    link_to_a_directory(&clone_directory.join(".git").join("linked"), &outside);

    before.restored(&clone_directory);

    assert!(!root.path().join("clones").exists());
    assert_eq!(
        fs::read_to_string(outside.join("kept.txt")).expect("the file outside"),
        "kept"
    );
}

fn line_endings_under(configuration: &str) -> Vec<String> {
    let home = tempfile::tempdir().expect("a home directory");
    let file = home.path().join(".gitconfig");
    fs::write(&file, configuration).expect("the home directory is writable");
    fs::write(home.path().join("windows.inc"), "[core]\nautocrlf = true\n")
        .expect("the home directory is writable");
    GitConfiguration::kept_in(home.path(), file)
        .line_endings(&home.path().join("notes").join(".git"))
        .expect("the configuration reads")
        .into_iter()
        .map(|setting| setting.to_string())
        .collect()
}

#[test]
fn a_clone_takes_the_line_endings_the_machines_git_configuration_sets_and_nothing_else_it_sets() {
    for (configuration, settings) in [
        ("", vec![]),
        (
            "[core]\nautocrlf = true\n[url \"file:///no/such/place/\"]\ninsteadOf = file://\n",
            vec!["core.autocrlf=true"],
        ),
        ("[core]\nautocrlf\n", vec!["core.autocrlf=true"]),
        ("[core]\nautocrlf = input\n", vec!["core.autocrlf=input"]),
        ("[core]\neol = crlf\n", vec!["core.eol=crlf"]),
        (
            "[include]\npath = ~/windows.inc\n",
            vec!["core.autocrlf=true"],
        ),
        (
            "[includeIf \"gitdir:**/notes/.git\"]\npath = windows.inc\n",
            vec!["core.autocrlf=true"],
        ),
        (
            "[includeIf \"gitdir:**/elsewhere/.git\"]\npath = windows.inc\n",
            vec![],
        ),
    ] {
        assert_eq!(
            line_endings_under(configuration),
            settings,
            "{configuration}"
        );
    }
}

fn half_cloned_into(directory: &Path) {
    fs::create_dir_all(directory.join(".git").join("objects")).expect("a directory");
    fs::write(directory.join("tracked.txt"), "half a file").expect("a file");
}

fn entries_of(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .expect("the directory is there")
        .map(|entry| {
            let name = entry.expect("the entry can be read").file_name();
            name.to_string_lossy().into_owned()
        })
        .collect()
}

#[test]
fn a_failed_clone_leaves_none_of_the_folders_it_made() {
    let root = tempfile::tempdir().expect("a directory");
    let personal = root.path().join("personal");
    fs::create_dir(&personal).expect("a directory");
    fs::write(personal.join("alices.txt"), "as Alice has it\n").expect("a file");

    for made in [
        personal.join("notes"),
        personal.join("made").join("above").join("notes"),
    ] {
        let before = Before::of(&made);
        half_cloned_into(&made);
        before.restored(&made);

        assert_eq!(entries_of(&personal), ["alices.txt"]);
    }
}

#[test]
fn a_failed_clone_leaves_an_empty_folder_that_was_there_empty() {
    let there_before = tempfile::tempdir().expect("an empty directory");

    let before = Before::of(there_before.path());
    half_cloned_into(there_before.path());
    before.restored(there_before.path());

    assert_eq!(entries_of(there_before.path()), Vec::<String>::new());
}

#[test]
fn a_failed_clone_leaves_a_folder_that_was_there_with_its_files() {
    let there_before = tempfile::tempdir().expect("a directory with files");
    let file = there_before.path().join("unpacked.txt");
    fs::write(&file, "as Alice has it\n").expect("a file");

    Before::of(there_before.path()).restored(there_before.path());

    assert_eq!(entries_of(there_before.path()), ["unpacked.txt"]);
    assert_eq!(
        fs::read_to_string(file).expect("the file"),
        "as Alice has it\n"
    );
}

fn a_server_answering(answers: &'static [&'static str]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("the port's address");
    thread::spawn(move || {
        for answer in answers {
            let (mut connection, _) = listener.accept().expect("a connection");
            let _ = connection.read(&mut [0_u8; 4096]);
            let _ = connection.write_all(answer.as_bytes());
        }
    });
    format!("http://{address}/Alice/notes.git")
}

fn transport_to(address: &str, options: &http::Options) -> http::Transport<http::reqwest::Remote> {
    let url = gix::url::parse(address).expect("an address");
    let mut transport = http::connect(url, Protocol::V2, false);
    transport.configure(options).expect("options it takes");
    transport
}

fn asked(transport: &mut http::Transport<http::reqwest::Remote>) -> gix::Error {
    match transport.handshake(Service::UploadPack, &[]) {
        Ok(_) => panic!("no answer of this server is an advertisement"),
        Err(error) => gix::Error::from_error(error),
    }
}

#[test]
fn a_fetch_sent_elsewhere_once_it_showed_its_sign_in_is_known_to_have_been_redirected() {
    let allowance = Allowance::until(Deadline::after(
        SystemClock.instant(),
        Duration::from_secs(60),
    ));
    let address = a_server_answering(&[REFUSED, MOVED]);
    let mut transport = transport_to(&address, &allowance.of_each_request());

    let refused = asked(&mut transport);
    let moved = asked(&mut transport);

    assert!(!refused_to_follow_a_redirect(&refused), "{refused:#}");
    assert!(refused_to_follow_a_redirect(&moved), "{moved:#}");
}

#[test]
fn a_clone_sent_elsewhere_once_it_showed_its_sign_in_follows() {
    let address = a_server_answering(&[REFUSED, MOVED, UNAVAILABLE]);

    let mut transport = transport_to(&address, &waiting_however_long_it_takes());

    asked(&mut transport);
    asked(&mut transport);

    let followed_to = transport.to_url().to_string();
    assert!(followed_to.ends_with("/Alice/journal.git"), "{followed_to}");
}

fn starting_from_a_client_that_waits_for_nothing(options: http::Options) -> http::Options {
    let backend = options.backend.clone().expect("options of this transport");
    let mut waiting = backend
        .lock()
        .expect("options nothing holds")
        .downcast_mut::<http::reqwest::Options>()
        .and_then(|options| options.configure_client.take())
        .expect("a client it configures");
    let backend = http::reqwest::Options {
        configure_client: Some(Box::new(move |client| {
            waiting(client.timeout(Duration::ZERO))
        })),
        configure_request: None,
    };
    http::Options {
        backend: Some(Arc::new(Mutex::new(backend))),
        ..options
    }
}

#[test]
fn a_clone_waits_for_an_answer_however_long_it_takes() {
    let address = a_server_answering(&[UNAVAILABLE]);
    let options = starting_from_a_client_that_waits_for_nothing(waiting_however_long_it_takes());

    let refusal = asked(&mut transport_to(&address, &options));

    assert!(
        refusal
            .iter_errors()
            .filter_map(|cause| cause.downcast_ref::<gix_reqwest::Error>())
            .any(gix_reqwest::Error::is_status),
        "{refusal:#}"
    );
}
