use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use child_answer::{
    ask,
    git_environment::{git_command, unredirected, without_a_console_window},
    spawn_attached,
};
use secrecy::{ExposeSecret, SecretString};

use super::{Attended, Runs, Said};

const TOKEN_VARIABLES: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

const HANDED_TOKEN: &str = "GH_TOKEN";

const POLLED_EVERY: Duration = Duration::from_millis(200);

pub(crate) struct Processes;

fn gh_command(program: &Path, arguments: &[&str]) -> Command {
    let mut command = unredirected(program);
    for variable in TOKEN_VARIABLES {
        command.env_remove(variable);
    }
    command.args(arguments);
    command
}

fn said_by(command: &mut Command) -> Result<Said, String> {
    let answered = ask(command).map_err(|could_not_ask| could_not_ask.to_string())?;
    Ok(Said {
        code: answered.status.code(),
        stderr: answered.complaint(),
        stdout: answered.stdout,
    })
}

impl Runs for Processes {
    fn gh(
        &self,
        program: &Path,
        arguments: &[&str],
        token: Option<&SecretString>,
    ) -> Result<Said, String> {
        let mut command = gh_command(program, arguments);
        without_a_console_window(&mut command);
        if let Some(token) = token {
            command.env(HANDED_TOKEN, token.expose_secret());
        }
        said_by(&mut command)
    }

    fn gh_attended(
        &self,
        program: &Path,
        arguments: &[&str],
        within: Duration,
    ) -> Result<Attended, String> {
        let deadline = Instant::now() + within;
        let mut child = spawn_attached(&mut gh_command(program, arguments))
            .map_err(|could_not_ask| could_not_ask.to_string())?;
        loop {
            if let Some(status) = child.try_wait().map_err(|cause| cause.to_string())? {
                return Ok(Attended::Finished {
                    succeeded: status.success(),
                });
            }
            if Instant::now() >= deadline {
                child.kill().map_err(|cause| cause.to_string())?;
                child.wait().map_err(|cause| cause.to_string())?;
                return Ok(Attended::OutOfTime);
            }
            std::thread::sleep(POLLED_EVERY);
        }
    }

    fn git(&self, arguments: &[&str]) -> Result<Said, String> {
        let mut command = git_command();
        command.args(arguments);
        said_by(&mut command)
    }
}
