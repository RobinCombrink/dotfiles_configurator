use std::{
    fs,
    path::{Path, PathBuf},
};

use child_answer::{ask, git_environment::unredirected};
use clock::{Clock, Deadline, SystemClock};
use git_seeding::process_of_its_own;
use platform::Platform;
use secrecy::SecretString;
use tempfile::TempDir;

use super::{DEADLINE, a_fake_clock};
use crate::gh::{
    Answering, Attended, Runs, Said, Started,
    processes::{POLLED_EVERY, Processes},
};

const ANSWERING: &str = "answering";
const NEVER_ENDING: &str = "never-ending";
const SUCCEEDING: &str = "succeeding";

const ON_WINDOWS: &str = "@echo off\r\n\
    if \"%1\"==\"never-ending\" goto again\r\n\
    if \"%1\"==\"succeeding\" exit /b 0\r\n\
    echo handed [%GH_TOKEN%]\r\n\
    echo asked for %1>&2\r\n\
    exit /b 4\r\n\
    :again\r\n\
    goto again\r\n";

const ELSEWHERE: &str = "#!/bin/sh\n\
    if [ \"$1\" = never-ending ]; then exec sleep 1000; fi\n\
    if [ \"$1\" = succeeding ]; then exit 0; fi\n\
    echo \"handed [$GH_TOKEN]\"\n\
    echo \"asked for $1\" >&2\n\
    exit 4\n";

struct LocalProgram {
    started: Started,
    _directory: TempDir,
}

impl LocalProgram {
    fn standing_in_for_gh() -> Self {
        let directory = tempfile::tempdir().expect("a directory");
        Self {
            started: Started {
                program: program_within(directory.path()),
                variables: Vec::new(),
                cleared: Vec::new(),
            },
            _directory: directory,
        }
    }
}

fn program_within(directory: &Path) -> PathBuf {
    match Platform::this_machine() {
        Platform::Windows => {
            let program = directory.join("gh.cmd");
            fs::write(&program, ON_WINDOWS).expect("a writable directory");
            program
        }
        Platform::Elsewhere => {
            let script = directory.join("gh.sh");
            fs::write(&script, ELSEWHERE).expect("a writable directory");
            placed_by_another_process(&script, &directory.join("gh"))
        }
    }
}

fn placed_by_another_process(script: &Path, program: &Path) -> PathBuf {
    let mut placing = unredirected("install");
    placing.args(["-m", "700"]).args([script, program]);
    ask(&mut placing)
        .expect("install runs")
        .required()
        .expect("the script is placed");
    program.to_path_buf()
}

fn parts_of(said: &Said) -> (Option<i32>, String, &str) {
    let output = String::from_utf8_lossy(&said.standard_output);
    (said.code, output.trim().to_owned(), &said.standard_error)
}

#[test]
fn a_gh_is_answered_for_by_its_exit_code_its_output_and_the_token_it_was_handed() {
    let program = LocalProgram::standing_in_for_gh();
    let token = SecretString::from("token-of-alice");

    for (handed, output) in [
        (Some(&token), "handed [token-of-alice]"),
        (None, "handed []"),
    ] {
        let said = Processes { clock: SystemClock }
            .gh(&program.started, &[ANSWERING], handed)
            .expect("the program runs");

        assert_eq!(
            parts_of(&said),
            (Some(4), output.to_owned(), "asked for answering")
        );
    }
}

#[test]
fn a_gh_answering_before_its_deadline_is_answered_for() {
    let program = LocalProgram::standing_in_for_gh();

    let answered = Processes { clock: SystemClock }
        .gh_before(
            &program.started,
            &[ANSWERING],
            Deadline::after(SystemClock.instant(), DEADLINE),
        )
        .expect("the program runs");

    let Answering::Said(said) = answered else {
        panic!("the program answered out of time");
    };
    assert_eq!(
        parts_of(&said),
        (Some(4), "handed []".to_owned(), "asked for answering")
    );
}

#[test]
fn a_gh_still_running_at_its_deadline_is_ended_out_of_time() {
    let program = LocalProgram::standing_in_for_gh();
    let (clock, control) = a_fake_clock();
    let deadline = Deadline::after(clock.instant(), DEADLINE);
    let processes = Processes { clock };

    let late = control.run_advancing(POLLED_EVERY, || {
        processes.gh_before(&program.started, &[NEVER_ENDING], deadline)
    });

    assert!(matches!(late, Ok(Answering::OutOfTime)));
}

#[test]
fn a_gh_attended_says_whether_it_succeeded() {
    let program = LocalProgram::standing_in_for_gh();
    let attended = |arguments: &[&str]| {
        Processes { clock: SystemClock }.gh_attended(&program.started, arguments, DEADLINE)
    };

    assert!(matches!(
        attended(&[SUCCEEDING]),
        Ok(Attended::Finished { succeeded: true })
    ));
    assert!(matches!(
        attended(&[ANSWERING]),
        Ok(Attended::Finished { succeeded: false })
    ));
}

#[test]
fn a_gh_attended_past_its_time_is_ended() {
    let program = LocalProgram::standing_in_for_gh();
    let (clock, control) = a_fake_clock();
    let processes = Processes { clock };

    let late = control.run_advancing(POLLED_EVERY, || {
        processes.gh_attended(&program.started, &[NEVER_ENDING], DEADLINE)
    });

    assert!(matches!(late, Ok(Attended::OutOfTime)));
}

fn with_a_git_configuration_of_its_own(test: &str, holding: &str, scenario: impl FnOnce()) {
    let Some(apart) = process_of_its_own::running(
        &format!("gh::processes::tests::against_programs::{test}"),
        scenario,
    ) else {
        return;
    };
    let configuration = apart.home().join(".gitconfig");
    fs::write(&configuration, holding).expect("a writable home directory");

    apart.with("GIT_CONFIG_GLOBAL", configuration).succeeds();
}

#[test]
fn a_git_is_answered_for_by_its_exit_code_and_every_value_its_configuration_holds() {
    with_a_git_configuration_of_its_own(
        "a_git_is_answered_for_by_its_exit_code_and_every_value_its_configuration_holds",
        "[credential \"https://github.com\"]\n\thelper = manager\n\thelper = store\n",
        || {
            let held_for = |url: &str| {
                let said = Processes { clock: SystemClock }
                    .git(&[
                        "config",
                        "--global",
                        "--get-all",
                        &format!("credential.{url}.helper"),
                    ])
                    .expect("git runs");
                (
                    said.code,
                    String::from_utf8(said.standard_output).expect("git speaks text"),
                )
            };

            assert_eq!(
                held_for("https://github.com"),
                (Some(0), "manager\nstore\n".to_owned())
            );
            assert_eq!(
                held_for("https://gist.github.com"),
                (Some(1), String::new())
            );
        },
    );
}
