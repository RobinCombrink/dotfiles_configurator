use std::{fs, path::Path};

use child_answer::{ask, git_environment::unredirected};
use clock::{Clock, Deadline, SystemClock};
use platform::Platform;
use secrecy::SecretString;
use tempfile::TempDir;

use super::{DEADLINE, a_fake_clock};
use crate::gh::{
    Answering, Attended, Runs, Said, Started,
    processes::{POLLED_EVERY, Processes},
};

const A_PROCESS_OF_ITS_OWN: &str = "PROCESSES_TEST_PROCESS";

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
        let (name, script) = match Platform::this_machine() {
            Platform::Windows => ("gh.cmd", ON_WINDOWS),
            Platform::Elsewhere => ("gh", ELSEWHERE),
        };
        let program = directory.path().join(name);
        fs::write(&program, script).expect("a writable directory");
        runnable(&program);
        Self {
            started: Started {
                program,
                variables: Vec::new(),
                cleared: Vec::new(),
            },
            _directory: directory,
        }
    }
}

#[cfg(unix)]
fn runnable(program: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(program, fs::Permissions::from_mode(0o700)).expect("the script is ours");
}

#[cfg(not(unix))]
fn runnable(_program: &Path) {}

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
fn a_gh_asked_before_a_deadline_is_answered_for_or_ended_out_of_time() {
    let program = LocalProgram::standing_in_for_gh();
    let answered = Processes { clock: SystemClock }
        .gh_before(
            &program.started,
            &[ANSWERING],
            Deadline::after(SystemClock.instant(), DEADLINE),
        )
        .expect("the program runs");
    let (clock, control) = a_fake_clock();
    let deadline = Deadline::after(clock.instant(), DEADLINE);
    let processes = Processes { clock };

    let late = control.run_advancing(POLLED_EVERY, || {
        processes.gh_before(&program.started, &[NEVER_ENDING], deadline)
    });

    let Answering::Said(said) = answered else {
        panic!("the program answered out of time");
    };
    assert_eq!(
        parts_of(&said),
        (Some(4), "handed []".to_owned(), "asked for answering")
    );
    assert!(matches!(late, Ok(Answering::OutOfTime)));
}

#[test]
fn a_gh_attended_says_whether_it_succeeded_or_is_ended_out_of_time() {
    let program = LocalProgram::standing_in_for_gh();
    let attended = |arguments: &[&str]| {
        Processes { clock: SystemClock }.gh_attended(&program.started, arguments, DEADLINE)
    };
    let (clock, control) = a_fake_clock();
    let processes = Processes { clock };

    let late = control.run_advancing(POLLED_EVERY, || {
        processes.gh_attended(&program.started, &[NEVER_ENDING], DEADLINE)
    });

    assert!(matches!(
        attended(&[SUCCEEDING]),
        Ok(Attended::Finished { succeeded: true })
    ));
    assert!(matches!(
        attended(&[ANSWERING]),
        Ok(Attended::Finished { succeeded: false })
    ));
    assert!(matches!(late, Ok(Attended::OutOfTime)));
}

fn with_a_git_configuration_of_its_own(test: &str, holding: &str, scenario: impl FnOnce()) {
    if std::env::var_os(A_PROCESS_OF_ITS_OWN).is_some() {
        scenario();
        return;
    }

    let home = tempfile::tempdir().expect("a home directory");
    let configuration = home.path().join(".gitconfig");
    fs::write(&configuration, holding).expect("a writable home directory");
    let mut child = unredirected(std::env::current_exe().expect("this test binary"));
    for (inherited, _) in std::env::vars_os() {
        if inherited.to_string_lossy().starts_with("GIT_") {
            child.env_remove(inherited);
        }
    }
    child
        .args([
            "--exact",
            "--nocapture",
            &format!("gh::processes::tests::against_programs::{test}"),
        ])
        .current_dir(home.path())
        .env(A_PROCESS_OF_ITS_OWN, "1")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", &configuration);

    let ran = ask(&mut child).expect("this test binary runs");

    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(
        ran.succeeded() && said.contains("1 passed"),
        "{said}\n{}",
        ran.complaint()
    );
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
