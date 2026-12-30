use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::Duration;

use child_answer::git_environment::unredirected;
use child_answer::spawn_attached;
use clock::{Clock, Deadline, SystemClock};

const ROLE_VARIABLE: &str = "STANDARD_HANDLES_TEST_ROLE";
const DIRECTORY_VARIABLE: &str = "STANDARD_HANDLES_TEST_DIRECTORY";
const SPAWNER: &str = "spawn-a-lingering-child-and-exit";
const LINGERER: &str = "linger-until-released";

const LINGERING_AT_MOST: Duration = Duration::from_secs(30);
const THE_PIPE_CLOSES_WITHIN: Duration = Duration::from_secs(5);
const THE_CHILD_STARTS_WITHIN: Duration = Duration::from_secs(10);
const BETWEEN_LOOKS: Duration = Duration::from_millis(20);

pub fn run() {
    match std::env::var(ROLE_VARIABLE).as_deref() {
        Ok(SPAWNER) => spawn_a_lingering_child_and_exit(),
        Ok(LINGERER) => linger_until_released(),
        _ => {
            libtest_filter::exit_when_named();
            the_pipe_closes_when_the_spawner_exits();
        }
    }
}

fn directory() -> PathBuf {
    PathBuf::from(std::env::var(DIRECTORY_VARIABLE).expect("the directory to report through"))
}

fn spawn_a_lingering_child_and_exit() {
    let mut command = unredirected(std::env::current_exe().expect("this test binary's own path"));
    command
        .env(ROLE_VARIABLE, LINGERER)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = child_answer::spawn_detached(&mut command);
}

fn linger_until_released() {
    let directory = directory();
    std::fs::write(directory.join("started"), "").expect("to report having started");
    let release = directory.join("release");
    let clock = SystemClock;
    let giving_up = Deadline::after(clock.instant(), LINGERING_AT_MOST);
    while !giving_up.passed(clock.instant()) && !release.exists() {
        clock.sleep_blocking(BETWEEN_LOOKS);
    }
}

fn the_pipe_closes_when_the_spawner_exits() {
    let directory = tempfile::tempdir().expect("a directory for the child to report through");
    let mut spawner = spawn_attached(
        unredirected(std::env::current_exe().expect("this test binary's own path"))
            .env(ROLE_VARIABLE, SPAWNER)
            .env(DIRECTORY_VARIABLE, directory.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit()),
    )
    .expect("to spawn the spawner");
    let pipe = spawner
        .stdout
        .take()
        .expect("the spawner's end of the pipe");
    let status = spawner.wait().expect("to wait for the spawner");
    assert!(status.success(), "the spawner exited as {status}");

    appears(&directory.path().join("started"), THE_CHILD_STARTS_WITHIN);
    let closed_within = closes_within(pipe, THE_PIPE_CLOSES_WITHIN);
    std::fs::write(directory.path().join("release"), "").expect("to release the lingering child");

    assert!(
        closed_within.is_some(),
        "the pipe was still open {:?} after the spawner exited, so its lingering child holds it",
        THE_PIPE_CLOSES_WITHIN
    );
    println!(
        "the pipe closed {:?} after the spawner exited, with its child still lingering",
        closed_within.expect("the duration just asserted")
    );
}

fn appears(reported: &Path, within: Duration) {
    let clock = SystemClock;
    let giving_up = Deadline::after(clock.instant(), within);
    while !giving_up.passed(clock.instant()) {
        if reported.exists() {
            return;
        }
        clock.sleep_blocking(BETWEEN_LOOKS);
    }
    panic!("the lingering child never reported having started, so nothing outlived the spawner");
}

#[expect(
    clippy::disallowed_methods,
    reason = "a pipe still open at the deadline is the answer this test measures"
)]
fn closes_within(mut pipe: impl Read + Send + 'static, within: Duration) -> Option<Duration> {
    let (closed, reached) = mpsc::channel();
    std::thread::spawn(move || {
        let clock = SystemClock;
        let began = clock.instant();
        let mut read = Vec::new();
        let _ = pipe.read_to_end(&mut read);
        let _ = closed.send(clock.elapsed(began));
    });
    reached.recv_timeout(within).ok()
}
