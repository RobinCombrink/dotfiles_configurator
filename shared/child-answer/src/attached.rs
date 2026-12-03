use crate::CouldNotAsk;
use std::process::{Child, Command};

/// ```
/// let mut waiting = child_answer::git_environment::git_command();
/// waiting.arg("--version");
///
/// let mut started = child_answer::spawn_attached(&mut waiting).expect("git is on PATH");
///
/// assert!(started.wait().expect("the child is held").success());
/// ```
#[expect(
    clippy::disallowed_methods,
    reason = "spawn_attached is the launch of a child its caller holds"
)]
pub fn spawn_attached(command: &mut Command) -> Result<Child, CouldNotAsk> {
    command
        .spawn()
        .map_err(|cause| CouldNotAsk::starting(command, cause))
}
