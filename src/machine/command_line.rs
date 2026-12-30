use {
    crate::{
        configuration::{Shell, ShellCommand},
        machine::CommandOutput,
    },
    anyhow::anyhow,
    std::fmt::Display,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLine {
    pub program: &'static str,
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
}

impl CommandLine {
    pub fn of(program: &'static str, arguments: Vec<String>) -> Self {
        Self {
            program,
            arguments,
            environment: Vec::new(),
        }
    }

    pub fn within(self, environment: Vec<(String, String)>) -> Self {
        Self {
            environment,
            ..self
        }
    }

    pub fn failure(&self, output: &CommandOutput) -> anyhow::Error {
        anyhow!(
            "{self} failed, {}:\n{}\n{}",
            output.exited,
            output.standard_output.trim(),
            output.standard_error.trim()
        )
    }
}

impl From<ShellCommand<'_>> for CommandLine {
    fn from(command: ShellCommand<'_>) -> Self {
        let opening: &[&str] = match command.shell {
            Shell::Bash => &["-c"],
            Shell::CommandPrompt => &["/C"],
            Shell::PowerShell => &["-NoProfile", "-Command"],
            Shell::Wsl => &["--", "bash", "-c"],
        };
        let arguments = opening
            .iter()
            .map(|argument| (*argument).to_owned())
            .chain([command.arguments.join(" ")])
            .collect();
        CommandLine::of(command.shell.program(), arguments)
    }
}

impl Display for CommandLine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {}", self.program, self.arguments.join(" "))
    }
}

#[cfg(test)]
mod tests;
