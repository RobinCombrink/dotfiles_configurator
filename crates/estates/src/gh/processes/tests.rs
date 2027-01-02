use std::time::Duration;

use chrono::{DateTime, Utc};
use clock::{Clock, FakeClock};

use std::{ffi::OsStr, path::PathBuf};

use super::{Attending, POLLED_EVERY, attended_within, gh_command};
use crate::gh::{Attended, Started};

mod against_programs;

const DEADLINE: Duration = Duration::from_secs(600);

struct Sign {
    finishes_after: Option<usize>,
    asked: usize,
    ended: bool,
}

impl Sign {
    fn never_finishing() -> Self {
        Self {
            finishes_after: None,
            asked: 0,
            ended: false,
        }
    }

    fn finishing_after(polls: usize) -> Self {
        Self {
            finishes_after: Some(polls),
            ..Self::never_finishing()
        }
    }
}

impl Attending for Sign {
    fn finished(&mut self) -> Result<Option<bool>, String> {
        self.asked += 1;
        Ok(self
            .finishes_after
            .filter(|polls| self.asked > *polls)
            .map(|_| true))
    }

    fn ended(&mut self) -> Result<(), String> {
        self.ended = true;
        Ok(())
    }
}

fn a_fake_clock() -> (FakeClock, clock::TimeControl) {
    FakeClock::at(DateTime::<Utc>::UNIX_EPOCH)
}

#[test]
fn a_sign_in_still_running_at_its_deadline_is_ended_out_of_time() {
    let (clock, control) = a_fake_clock();
    let started = clock.instant();
    let mut sign = Sign::never_finishing();

    let attended = control.run_advancing(POLLED_EVERY, || {
        attended_within(&mut sign, &clock, DEADLINE)
    });

    assert!(matches!(attended, Ok(Attended::OutOfTime)));
    assert!(sign.ended);
    let waited = clock.elapsed(started);
    assert!(waited >= DEADLINE, "ended after {waited:?}");
    assert!(waited < DEADLINE + POLLED_EVERY, "ended after {waited:?}");
}

#[test]
fn a_sign_in_finishing_before_its_deadline_is_left_to_finish() {
    let (clock, control) = a_fake_clock();
    let mut sign = Sign::finishing_after(3);

    let attended = control.run_advancing(POLLED_EVERY, || {
        attended_within(&mut sign, &clock, DEADLINE)
    });

    assert!(matches!(
        attended,
        Ok(Attended::Finished { succeeded: true })
    ));
    assert!(!sign.ended);
}

#[test]
fn a_gh_started_clearing_a_variable_is_started_without_it() {
    let started = Started {
        program: PathBuf::from("gh"),
        variables: vec![("SAMPLE_MARK".into(), "1".into())],
        cleared: vec!["GH_CONFIG_DIR".into()],
    };

    let command = gh_command(&started, &["auth", "status"]);

    let environment: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    assert!(
        environment.contains(&(OsStr::new("GH_CONFIG_DIR"), None)),
        "{environment:?}"
    );
    assert!(
        environment.contains(&(OsStr::new("SAMPLE_MARK"), Some(OsStr::new("1")))),
        "{environment:?}"
    );
}

#[test]
fn a_gh_is_started_without_any_token_the_environment_holds() {
    let started = Started {
        program: PathBuf::from("gh"),
        variables: Vec::new(),
        cleared: Vec::new(),
    };

    let command = gh_command(&started, &["auth", "status"]);

    let environment: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    for variable in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
    ] {
        assert!(
            environment.contains(&(OsStr::new(variable), None)),
            "{variable} in {environment:?}"
        );
    }
}
