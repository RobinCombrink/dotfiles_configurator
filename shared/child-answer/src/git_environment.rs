use crate::{Answered, CouldNotAsk, ask};
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

// Measured 2026-07-31 and again 2026-08-09: git exports every REDIRECTING_VARIABLES entry to the
// hook processes it runs, and each one outranks -C and the child's working directory, so a git
// child spawned inside a hook reports the hook's own repository however it was pointed elsewhere.
pub const REDIRECTING_VARIABLES: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

pub const INJECTING_VARIABLES: [&str; 2] = ["GIT_CONFIG_COUNT", "GIT_CONFIG_PARAMETERS"];

pub fn git_command() -> Command {
    let mut command = unredirected("git");
    without_a_console_window(&mut command);
    command
}

/// ```
/// let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
///
/// let answered = child_answer::git_environment::git_in(here, &["--version"])
///     .expect("git is on PATH");
///
/// assert!(answered.said().expect("git speaks text").starts_with("git version"));
/// ```
pub fn git_in(directory: &Path, arguments: &[&str]) -> Result<Answered, CouldNotAsk> {
    ask(&mut asking_git_in(directory, arguments))
}

fn asking_git_in(directory: &Path, arguments: &[&str]) -> Command {
    let mut command = git_command();
    command.arg("-C").arg(directory).args(arguments);
    command
}

#[expect(
    clippy::disallowed_methods,
    reason = "credential_command builds the one child that keeps the injecting variables"
)]
pub fn credential_command() -> Command {
    let mut command = Command::new("git");
    for redirecting in REDIRECTING_VARIABLES {
        command.env_remove(redirecting);
    }
    command.arg("credential");
    command
}

#[expect(
    clippy::disallowed_methods,
    reason = "unredirected is the builder every other child starts from"
)]
pub fn unredirected(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    for inherited in REDIRECTING_VARIABLES.into_iter().chain(INJECTING_VARIABLES) {
        command.env_remove(inherited);
    }
    command
}

#[cfg(windows)]
pub fn without_a_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn without_a_console_window(_command: &mut Command) {}

#[cfg(test)]
mod tests;
