use {
    crate::{
        desired_state::{DesiredState, ResolvedResource},
        reporting::{Audience, Reported, Screen},
    },
    octocrab::Octocrab,
    std::sync::{Arc, Mutex},
    tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        task::JoinHandle,
    },
};

pub(crate) const HOME_DIRECTORY: &str = "/home/Alice";

pub(crate) fn other_than_what_every_change_set_carries(
    desired_state: &DesiredState,
) -> Vec<&ResolvedResource> {
    desired_state
        .resources
        .iter()
        .filter(|resource| !resource.is_the_runs())
        .collect()
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Transcript {
    shown: Arc<Mutex<Vec<Reported>>>,
    logged: Arc<Mutex<Vec<Reported>>>,
}

impl Audience for Transcript {
    fn shown(&mut self, reported: &Reported) {
        self.shown.lock().unwrap().push(reported.clone());
    }

    fn logged(&mut self, reported: &Reported) {
        self.logged.lock().unwrap().push(reported.clone());
    }
}

impl Transcript {
    pub(crate) fn screen(&self) -> Screen {
        Screen::Lines(Box::new(self.clone()))
    }

    pub(crate) fn everything_shown(&self) -> Vec<Reported> {
        self.shown.lock().unwrap().clone()
    }

    pub(crate) fn everything_logged(&self) -> Vec<Reported> {
        self.logged.lock().unwrap().clone()
    }
}

// 2027-01-02: what GitHub answered a request without an account about `cli/cli`'s `docs` folder and
// its `LICENSE`.
pub(crate) const FOLDER_LISTING: &str = include_str!("github/tests/recordings/folder_listing.json");
pub(crate) const FILE_CONTENTS: &str = include_str!("github/tests/recordings/file_contents.json");

pub(crate) struct ServerAnswering {
    pub(crate) address: String,
    pub(crate) request_line: JoinHandle<String>,
}

pub(crate) async fn server_answering(status: &'static str, body: String) -> ServerAnswering {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let request_line = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4096];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut buffer).await.unwrap();
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
        }
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
             connection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
        String::from_utf8_lossy(&request)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned()
    });

    ServerAnswering {
        address: format!("http://{address}"),
        request_line,
    }
}

pub(crate) struct GitHubAnswering {
    pub(crate) client: Arc<Octocrab>,
    pub(crate) request_line: JoinHandle<String>,
}

pub(crate) async fn github_answering(status: &'static str, body: String) -> GitHubAnswering {
    let server = server_answering(status, body).await;
    let client = Octocrab::builder()
        .base_uri(server.address)
        .unwrap()
        .build()
        .unwrap();

    GitHubAnswering {
        client: Arc::new(client),
        request_line: server.request_line,
    }
}
