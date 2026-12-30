use {crate::machine::CommandOutput, anyhow::anyhow, std::fmt::Display};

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

impl Display for CommandLine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {}", self.program, self.arguments.join(" "))
    }
}
