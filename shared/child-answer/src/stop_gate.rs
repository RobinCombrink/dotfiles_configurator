use std::path::Path;
use std::process::Command;

use crate::git_environment::{unredirected, without_a_console_window};

const STOP_GATE: &str = "stop-gate";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopGate {
    command: String,
}

impl Default for StopGate {
    fn default() -> Self {
        StopGate::run_as(STOP_GATE)
    }
}

impl StopGate {
    pub fn run_as(command: &str) -> StopGate {
        StopGate {
            command: command.to_owned(),
        }
    }

    /// The command this gate runs as, which a caller names a subcommand after.
    ///
    /// ```
    /// use child_answer::stop_gate::StopGate;
    ///
    /// assert_eq!(StopGate::default().command(), "stop-gate");
    /// assert_eq!(StopGate::run_as("a-stub.bat").command(), "a-stub.bat");
    /// ```
    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn in_directory(&self, directory: &Path) -> Command {
        let mut command = unredirected(&self.command);
        without_a_console_window(&mut command);
        command.current_dir(directory);
        command
    }
}
