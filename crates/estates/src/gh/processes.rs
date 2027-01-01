use std::{
    io::{self, Read},
    process::{Child, Command, Stdio},
    thread::{self, JoinHandle},
    time::Duration,
};

use child_answer::{
    ask,
    git_environment::{git_command, unredirected, without_a_console_window},
    spawn_attached,
};
use clock::{Clock, Deadline};
use secrecy::{ExposeSecret, SecretString};

use super::{Answering, Attended, Runs, Said, Started};

const TOKEN_VARIABLES: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

const HANDED_TOKEN: &str = "GH_TOKEN";

const POLLED_EVERY: Duration = Duration::from_millis(200);

pub(crate) struct Processes<C> {
    pub(crate) clock: C,
}

pub(crate) trait Attending {
    fn finished(&mut self) -> Result<Option<bool>, String>;

    fn ended(&mut self) -> Result<(), String>;
}

impl Attending for Child {
    fn finished(&mut self) -> Result<Option<bool>, String> {
        self.try_wait()
            .map(|status| status.map(|status| status.success()))
            .map_err(|cause| cause.to_string())
    }

    fn ended(&mut self) -> Result<(), String> {
        self.kill().map_err(|cause| cause.to_string())?;
        self.wait().map_err(|cause| cause.to_string())?;
        Ok(())
    }
}

pub(crate) fn attended_within(
    attending: &mut impl Attending,
    clock: &impl Clock,
    within: Duration,
) -> Result<Attended, String> {
    let deadline = Deadline::after(clock.instant(), within);
    loop {
        if let Some(succeeded) = attending.finished()? {
            return Ok(Attended::Finished { succeeded });
        }
        if deadline.passed(clock.instant()) {
            attending.ended()?;
            return Ok(Attended::OutOfTime);
        }
        clock.sleep_blocking(POLLED_EVERY);
    }
}

pub(crate) fn gh_command(started: &Started, arguments: &[&str]) -> Command {
    let mut command = unredirected(&started.program);
    for variable in TOKEN_VARIABLES {
        command.env_remove(variable);
    }
    for variable in &started.cleared {
        command.env_remove(variable);
    }
    command.envs(started.variables.iter().map(|(name, value)| (name, value)));
    command.args(arguments);
    command
}

fn said_by(command: &mut Command) -> Result<Said, String> {
    let answered = ask(command).map_err(|could_not_ask| could_not_ask.to_string())?;
    Ok(Said {
        code: answered.status.code(),
        standard_error: answered.complaint(),
        standard_output: answered.stdout,
    })
}

fn read_aside(source: Option<impl Read + Send + 'static>) -> JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut read = Vec::new();
        if let Some(mut source) = source {
            source.read_to_end(&mut read)?;
        }
        Ok(read)
    })
}

fn all_read(reading: JoinHandle<io::Result<Vec<u8>>>) -> Result<Vec<u8>, String> {
    reading
        .join()
        .map_err(|_| "its answer could not be read".to_owned())?
        .map_err(|cause| cause.to_string())
}

fn answering_before(
    command: &mut Command,
    clock: &impl Clock,
    deadline: Deadline,
) -> Result<Answering, String> {
    let Some(within) = deadline.remaining(clock.instant()) else {
        return Ok(Answering::OutOfTime);
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn_attached(command).map_err(|could_not_ask| could_not_ask.to_string())?;
    let output = read_aside(child.stdout.take());
    let error = read_aside(child.stderr.take());
    if let Attended::OutOfTime = attended_within(&mut child, clock, within)? {
        return Ok(Answering::OutOfTime);
    }
    let status = child.wait().map_err(|cause| cause.to_string())?;
    Ok(Answering::Said(Said {
        code: status.code(),
        standard_output: all_read(output)?,
        standard_error: String::from_utf8_lossy(&all_read(error)?).trim().to_owned(),
    }))
}

impl<C: Clock> Runs for Processes<C> {
    fn gh(
        &self,
        started: &Started,
        arguments: &[&str],
        token: Option<&SecretString>,
    ) -> Result<Said, String> {
        let mut command = gh_command(started, arguments);
        without_a_console_window(&mut command);
        if let Some(token) = token {
            command.env(HANDED_TOKEN, token.expose_secret());
        }
        said_by(&mut command)
    }

    fn gh_before(
        &self,
        started: &Started,
        arguments: &[&str],
        deadline: Deadline,
    ) -> Result<Answering, String> {
        let mut command = gh_command(started, arguments);
        without_a_console_window(&mut command);
        answering_before(&mut command, &self.clock, deadline)
    }

    fn gh_attended(
        &self,
        started: &Started,
        arguments: &[&str],
        within: Duration,
    ) -> Result<Attended, String> {
        let mut child = spawn_attached(&mut gh_command(started, arguments))
            .map_err(|could_not_ask| could_not_ask.to_string())?;
        attended_within(&mut child, &self.clock, within)
    }

    fn git(&self, arguments: &[&str]) -> Result<Said, String> {
        let mut command = git_command();
        command.args(arguments);
        said_by(&mut command)
    }
}

#[cfg(test)]
mod tests;
