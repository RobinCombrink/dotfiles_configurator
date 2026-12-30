use {
    super::{names::GitHubAccount, resource::GitHubRepository},
    machine_manifest_document::EstateName,
    std::{fmt::Display, path::PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tool {
    Winget,
    Cargo,
    Claude,
    Wsl,
    Git,
    Uv,
    Dart,
    Dotnet,
    Fvm,
    Bash,
    PowerShell,
}

impl Tool {
    pub fn program(&self) -> &'static str {
        match self {
            Tool::Winget => "winget",
            Tool::Cargo => "cargo",
            Tool::Claude => "claude",
            Tool::Wsl => "wsl",
            Tool::Git => "git",
            Tool::Uv => "uv",
            Tool::Dart => "dart",
            Tool::Dotnet => "dotnet",
            Tool::Fvm => "fvm",
            Tool::Bash => "bash",
            Tool::PowerShell => "pwsh",
        }
    }
}

impl Display for Tool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.program())
    }
}

// ADR 0004
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Requirement {
    Tool(Tool),
    ClonedRepository {
        repository: GitHubRepository,
        clone_directory: PathBuf,
    },
    // ADR 0040
    CargoBinariesOnSearchPath,
    DartBinariesOnSearchPath,
    SignedIn {
        estate: EstateName,
        account: GitHubAccount,
    },
}

impl Display for Requirement {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Requirement::Tool(tool) => write!(formatter, "{tool} is not on the path"),
            Requirement::ClonedRepository { repository, .. } => {
                write!(formatter, "{repository} has not been cloned")
            }
            Requirement::CargoBinariesOnSearchPath => {
                formatter.write_str("cargo's bin directory is missing from PATH")
            }
            Requirement::DartBinariesOnSearchPath => {
                formatter.write_str("the bin directory dart install writes to is missing from PATH")
            }
            Requirement::SignedIn { estate, account } => write!(
                formatter,
                "{account}, the {estate} estate's account, is not signed in to gh"
            ),
        }
    }
}
