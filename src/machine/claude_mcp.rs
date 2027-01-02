use {
    crate::machine::{CommandLine, CommandOutput},
    configuration::{ClaudeMcpServer, Tool},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    Removed,
    NothingHeld,
}

impl Removal {
    // 2026-12-29: `claude mcp remove --scope <scope> <name>` exits 0 having removed a server. It
    // exits 1 both where that scope holds no such server, saying `No MCP server named "<name>" in
    // <scope> scope` on standard error, and where the scope is misspelled, saying `Invalid scope:
    // ...`. Claude Code 2.1.358 on Windows 11.
    pub fn read(output: &CommandOutput) -> Option<Self> {
        match (output.exited.succeeded(), says_no_such_server(output)) {
            (true, _) => Some(Removal::Removed),
            (false, true) => Some(Removal::NothingHeld),
            (false, false) => None,
        }
    }
}

// 2026-09-19: `claude mcp get <name>` exits 1 with an empty standard output and a standard
// error opening with this phrase when it holds no server under that name. Claude Code 2.1.278
// on Windows 11.
const NO_SUCH_SERVER: &str = "No MCP server named";

pub fn says_no_such_server(output: &CommandOutput) -> bool {
    output
        .standard_error
        .trim_start()
        .starts_with(NO_SUCH_SERVER)
}

pub fn removing(server: &ClaudeMcpServer) -> CommandLine {
    CommandLine::of(
        Tool::Claude.program(),
        vec![
            "mcp".to_owned(),
            "remove".to_owned(),
            "--scope".to_owned(),
            server.scope.as_argument().to_owned(),
            server.name.to_string(),
        ],
    )
}

// 2026-09-13: `claude mcp add` refuses a name it already holds, reporting "MCP server <name>
// already exists in local config", exiting 1 and leaving the registration unchanged. Claude Code
// 2.1.270 on Windows 11.
pub fn adding(server: &ClaudeMcpServer) -> CommandLine {
    let mut arguments = vec![
        "mcp".to_owned(),
        "add".to_owned(),
        "--scope".to_owned(),
        server.scope.as_argument().to_owned(),
        server.name.to_string(),
    ];
    for (key, value) in &server.environment {
        arguments.extend(["--env".to_owned(), format!("{key}={value}")]);
    }
    arguments.extend(["--".to_owned(), server.command.clone()]);
    arguments.extend(server.arguments.iter().cloned());
    CommandLine::of(Tool::Claude.program(), arguments)
}

#[cfg(test)]
mod tests;
