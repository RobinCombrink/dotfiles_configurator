use std::any::Any;
use std::fmt;
use std::io::{self, Write};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::thread;

#[derive(Debug)]
pub struct Answered {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: ExitStatus,
    invocation: String,
}

impl Answered {
    pub fn from_output(command: &Command, output: Output) -> Self {
        Self {
            stdout: output.stdout,
            stderr: output.stderr,
            status: output.status,
            invocation: invocation_of(command),
        }
    }

    pub fn succeeded(&self) -> bool {
        self.status.success()
    }

    /// ```
    /// let mut asking = child_answer::git_environment::git_command();
    /// asking.arg("--version");
    ///
    /// let answered = child_answer::ask(&mut asking).expect("git is on PATH");
    ///
    /// assert!(answered.said().expect("git speaks text").starts_with("git version"));
    /// ```
    pub fn said(&self) -> Result<&str, NotText> {
        std::str::from_utf8(&self.stdout).map_err(NotText)
    }

    pub fn complaint(&self) -> String {
        String::from_utf8_lossy(&self.stderr).trim().to_owned()
    }

    /// ```
    /// let nowhere = std::env::temp_dir().join("a-directory-that-is-not-there-xyz");
    ///
    /// let refused = child_answer::git_environment::git_in(&nowhere, &["status"])
    ///     .expect("git is on PATH")
    ///     .required()
    ///     .unwrap_err();
    ///
    /// assert!(refused.invocation().ends_with("status"));
    /// ```
    pub fn required(self) -> Result<Answered, Refused> {
        if self.succeeded() {
            return Ok(self);
        }
        Err(Refused {
            complaint: self.complaint(),
            status: self.status,
            invocation: self.invocation,
        })
    }
}

#[derive(Debug)]
pub struct Refused {
    invocation: String,
    status: ExitStatus,
    complaint: String,
}

impl Refused {
    pub fn invocation(&self) -> &str {
        &self.invocation
    }

    pub fn status(&self) -> ExitStatus {
        self.status
    }

    pub fn complaint(&self) -> &str {
        &self.complaint
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "`{}` refused with {}",
            self.invocation, self.status
        )?;
        if self.complaint.is_empty() {
            return Ok(());
        }
        write!(formatter, ": {}", self.complaint)
    }
}

impl std::error::Error for Refused {}

#[derive(Debug)]
pub struct NotText(std::str::Utf8Error);

impl fmt::Display for NotText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the answer is bytes that are not text: {}",
            self.0
        )
    }
}

impl std::error::Error for NotText {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

#[derive(Debug)]
pub struct CouldNotAsk {
    invocation: String,
    cause: io::Error,
}

impl CouldNotAsk {
    pub(crate) fn starting(command: &Command, cause: io::Error) -> Self {
        Self {
            invocation: invocation_of(command),
            cause,
        }
    }

    pub fn invocation(&self) -> &str {
        &self.invocation
    }

    pub fn cause(&self) -> &io::Error {
        &self.cause
    }
}

impl fmt::Display for CouldNotAsk {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "`{}` could not be run: {}",
            self.invocation, self.cause
        )
    }
}

impl std::error::Error for CouldNotAsk {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

/// ```
/// let mut asking =
///     child_answer::git_environment::unredirected("definitely-not-a-real-binary-xyz");
/// asking.arg("--version");
///
/// let refused = child_answer::ask(&mut asking).unwrap_err();
///
/// assert!(refused
///     .to_string()
///     .contains("definitely-not-a-real-binary-xyz --version"));
/// ```
#[expect(
    clippy::disallowed_methods,
    reason = "ask is the launch that waits for an answer"
)]
pub fn ask(command: &mut Command) -> Result<Answered, CouldNotAsk> {
    command
        .output()
        .map(|output| Answered::from_output(command, output))
        .map_err(|cause| CouldNotAsk {
            invocation: invocation_of(command),
            cause,
        })
}

/// ```
/// let mut asking = child_answer::git_environment::git_command();
/// asking.args(["hash-object", "--stdin"]);
///
/// let answered = child_answer::ask_feeding(&mut asking, b"hello\n").expect("git is on PATH");
///
/// assert_eq!(
///     answered.said().expect("git speaks text").trim(),
///     "ce013625030ba8dba906f756967f9e9ca394464a"
/// );
/// ```
#[expect(
    clippy::disallowed_methods,
    reason = "ask_feeding is the launch that waits for an answer to what it writes"
)]
pub fn ask_feeding(command: &mut Command, input: &[u8]) -> Result<Answered, CouldNotAsk> {
    let invocation = invocation_of(command);
    let could_not_ask = |cause| CouldNotAsk {
        invocation: invocation.clone(),
        cause,
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(could_not_ask)?;
    let mut feeding_end = child
        .stdin
        .take()
        .ok_or_else(|| could_not_ask(io::Error::other("the child was started without a stdin")))?;
    thread::scope(|scope| {
        let feeding = scope.spawn(move || feeding_end.write_all(input));
        let output = child.wait_with_output().map_err(could_not_ask)?;
        fed(feeding.join()).map_err(could_not_ask)?;
        Ok(Answered::from_output(command, output))
    })
}

fn fed(feeding: thread::Result<io::Result<()>>) -> io::Result<()> {
    match feeding {
        Ok(Err(stopped_reading)) if stopped_reading.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Ok(written) => written,
        Err(panicked) => Err(io::Error::other(format!(
            "feeding the child's stdin panicked: {}",
            panic_message(panicked.as_ref())
        ))),
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("with a payload that is not text")
}

fn invocation_of(command: &Command) -> String {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|piece| piece.to_string_lossy().into_owned())
        .collect::<Vec<String>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
