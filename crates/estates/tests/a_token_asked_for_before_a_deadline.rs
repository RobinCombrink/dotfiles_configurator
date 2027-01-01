use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{DateTime, Utc};
use clock::{Clock, Deadline, FakeClock, SystemClock};
use estates::{Account, Gh, Reached, Read, TokenUnanswered};
use platform::Platform;
use secrecy::ExposeSecret;

const DEADLINE: Duration = Duration::from_secs(600);
const ADVANCED_BY: Duration = Duration::from_millis(200);

fn alice() -> Reached<Read> {
    Reached::signed_in_through_a_fake(Account::try_from("alice").expect("an account"))
}

fn a_gh_in(directory: &Path, on_windows: &str, elsewhere: &str) -> PathBuf {
    let (name, script) = match Platform::this_machine() {
        Platform::Windows => ("gh.cmd", on_windows),
        Platform::Elsewhere => ("gh", elsewhere),
    };
    let gh = directory.join(name);
    fs::write(&gh, script).expect("a writable directory");
    runnable(&gh);
    gh
}

#[cfg(unix)]
fn runnable(program: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(program, fs::Permissions::from_mode(0o700)).expect("the script is ours");
}

#[cfg(not(unix))]
fn runnable(_program: &Path) {}

#[test]
fn a_gh_still_running_at_the_deadline_is_stopped_and_gives_no_token() {
    let directory = tempfile::tempdir().expect("a directory");
    let silent = a_gh_in(
        directory.path(),
        "@echo off\r\n:again\r\ngoto again\r\n",
        "#!/bin/sh\nexec sleep 1000\n",
    );
    let (clock, control) = FakeClock::at(DateTime::<Utc>::UNIX_EPOCH);
    let deadline = Deadline::after(clock.instant(), DEADLINE);
    let gh = Gh::timed_by(silent, clock);

    let late = control.run_advancing(ADVANCED_BY, || gh.token_before(&alice(), deadline));

    let Err(TokenUnanswered::OutOfTime { account }) = &late else {
        panic!("{late:?}");
    };
    assert_eq!(account, alice().account());
}

#[test]
fn a_gh_answering_before_the_deadline_gives_its_token() {
    let directory = tempfile::tempdir().expect("a directory");
    let answering = a_gh_in(
        directory.path(),
        "@echo token-of-alice\r\n",
        "#!/bin/sh\necho token-of-alice\n",
    );
    let deadline = Deadline::after(SystemClock.instant(), DEADLINE);

    let token = Gh::at(answering)
        .token_before(&alice(), deadline)
        .expect("a token");

    assert_eq!(token.secret().expose_secret(), "token-of-alice");
}
