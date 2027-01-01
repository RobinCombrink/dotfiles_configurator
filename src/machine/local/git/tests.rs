use {
    super::*,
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
