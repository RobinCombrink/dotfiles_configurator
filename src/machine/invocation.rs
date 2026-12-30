use {
    crate::{
        configuration::{
            BinaryName, ClaudeMcpServer, CrateName, CrateVersion, DotnetToolId, McpServerName,
            Tool, WingetPackageId,
        },
        machine::{
            CommandLine, CommandOutput, Replacement,
            build_cache::CloneName,
            workspace_reading::{Revision, WorkspaceReading},
        },
    },
    std::{
        collections::BTreeSet,
        fmt::Display,
        path::{Path, PathBuf},
    },
};

// ADR 0006
// ADR 0010
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReadInvocation {
    WingetInstalledPackages,
    WingetPackage { id: WingetPackageId },
    WingetUpgrades,
    CargoInstalledCrates,
    ClaudeMcpServer { name: McpServerName },
    UvInstalledTools,
    UvOutdatedTools,
    DotnetInstalledTools,
    DotnetToolSearch { id: DotnetToolId },
    FvmNewestStableRelease,
    FvmInstalledVersions,
    FvmContext,
}

impl ReadInvocation {
    pub fn tool(&self) -> Tool {
        match self {
            ReadInvocation::WingetInstalledPackages
            | ReadInvocation::WingetPackage { .. }
            | ReadInvocation::WingetUpgrades => Tool::Winget,
            ReadInvocation::CargoInstalledCrates => Tool::Cargo,
            ReadInvocation::ClaudeMcpServer { .. } => Tool::Claude,
            ReadInvocation::UvInstalledTools | ReadInvocation::UvOutdatedTools => Tool::Uv,
            ReadInvocation::DotnetInstalledTools | ReadInvocation::DotnetToolSearch { .. } => {
                Tool::Dotnet
            }
            ReadInvocation::FvmNewestStableRelease
            | ReadInvocation::FvmInstalledVersions
            | ReadInvocation::FvmContext => Tool::Fvm,
        }
    }

    pub fn arguments(&self) -> Vec<String> {
        match self {
            // 2026-08-02: winget sizes this table's columns to the data, not to the console,
            // whenever its output is redirected — measured at an 80-column console, where the
            // output was still 196 characters wide with nothing truncated.
            ReadInvocation::WingetInstalledPackages => vec![
                "list".to_owned(),
                "--accept-source-agreements".to_owned(),
                "--disable-interactivity".to_owned(),
            ],
            // 2026-09-26: the whole listing showed Android Studio only as `ARP\Machine\X64\Android
            // Studio`, while this form matched it to `Google.AndroidStudio`. winget v1.29.380 on
            // Windows 11.
            ReadInvocation::WingetPackage { id } => vec![
                "list".to_owned(),
                "--id".to_owned(),
                id.to_string(),
                "--exact".to_owned(),
                "--accept-source-agreements".to_owned(),
                "--disable-interactivity".to_owned(),
            ],
            // 2026-10-06: lists each installed package winget offers a newer version of, under
            // the columns Name, Id, Version, Available and Source, and closes on a count of them.
            // A package whose installed version winget cannot determine, or one pinned in winget,
            // is left out. winget v1.29.380 on Windows 11.
            ReadInvocation::WingetUpgrades => vec![
                "upgrade".to_owned(),
                "--accept-source-agreements".to_owned(),
                "--disable-interactivity".to_owned(),
            ],
            ReadInvocation::CargoInstalledCrates => {
                vec!["install".to_owned(), "--list".to_owned()]
            }
            ReadInvocation::ClaudeMcpServer { name } => {
                vec!["mcp".to_owned(), "get".to_owned(), name.to_string()]
            }
            // 2026-09-25: `uv tool list` prints each tool as `name vX.Y.Z` with its executables
            // indented beneath as `- name` lines. uv 0.10.12 on Windows 11.
            // 2026-10-07: `--show-version-specifiers` appends `[required: ==24.1.0]` to a tool
            // installed as `black==24.1.0` and nothing to one installed as `black@latest`. uv
            // 0.10.12 on Windows 11.
            ReadInvocation::UvInstalledTools => vec![
                "tool".to_owned(),
                "list".to_owned(),
                "--show-version-specifiers".to_owned(),
            ],
            // 2026-09-25: `--outdated` lists only the tools a newer version resolves for, as
            // `name vX.Y.Z [latest: A.B.C]`, and exits non-zero when the index cannot be reached.
            // Offline — `--offline` or `UV_OFFLINE` — it silently leaves out every tool it cannot
            // look up and exits 0, and `--no-offline` overrides the environment. uv 0.10.12 on
            // Windows 11.
            ReadInvocation::UvOutdatedTools => vec![
                "tool".to_owned(),
                "list".to_owned(),
                "--outdated".to_owned(),
                "--no-offline".to_owned(),
            ],
            // 2026-11-23: prints a heading row, a row of dashes, and one row per global tool
            // opening on its package id and the version it is installed at. .NET SDK 10.0.102 on
            // Windows 11.
            ReadInvocation::DotnetInstalledTools => {
                vec!["tool".to_owned(), "list".to_owned(), "--global".to_owned()]
            }
            // 2026-11-23: matches the term against ids and descriptions alike, so searching
            // csharp-ls also listed csharp-ls-vs and csharplspmcp, each in a row opening on its
            // package id and the newest stable version NuGet publishes; with nothing matching it
            // prints "Could not find any results." and exits 0. .NET SDK 10.0.102 on Windows 11.
            ReadInvocation::DotnetToolSearch { id } => {
                vec!["tool".to_owned(), "search".to_owned(), id.to_string()]
            }
            // 2026-12-30: prints one JSON object whose `channels.stable.version` is the newest
            // stable release, whatever `--limit` leaves in its `versions`. With the release list
            // out of reach it exits 69 and says why on standard error. fvm 4.4.1 on Windows 11.
            ReadInvocation::FvmNewestStableRelease => vec![
                "api".to_owned(),
                "releases".to_owned(),
                "--compress".to_owned(),
                "--limit".to_owned(),
                "1".to_owned(),
                "--filter-channel".to_owned(),
                "stable".to_owned(),
            ],
            // 2026-12-30: names each version by its folder, and beside it the release that folder
            // holds in `flutterSdkVersion` and whether it is set up in `isSetup`. fvm 4.4.1 on
            // Windows 11.
            ReadInvocation::FvmInstalledVersions => vec![
                "api".to_owned(),
                "list".to_owned(),
                "--compress".to_owned(),
                "--skip-size-calculation".to_owned(),
            ],
            // 2026-12-30: names the link `fvm global` moves in `context.globalCacheLink`, whether
            // or not that link exists. fvm 4.4.1 on Windows 11.
            ReadInvocation::FvmContext => vec![
                "api".to_owned(),
                "context".to_owned(),
                "--compress".to_owned(),
            ],
        }
    }
}

pub fn without_terminal_prompts() -> Vec<(String, String)> {
    vec![("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned())]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCargoSource {
    Registry { version: Option<CrateVersion> },
    Path { path: PathBuf },
}

// ADR 0022
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplacingInvocation {
    InstallCargoCrate {
        crate_name: CrateName,
        source: ResolvedCargoSource,
    },
}

impl DisplacingInvocation {
    pub fn command_line(&self) -> CommandLine {
        let DisplacingInvocation::InstallCargoCrate { crate_name, source } = self;
        let mut arguments = vec![
            "install".to_owned(),
            "--locked".to_owned(),
            "--force".to_owned(),
        ];
        match source {
            ResolvedCargoSource::Registry { version } => {
                if let Some(version) = version {
                    arguments.extend(["--version".to_owned(), version.to_string()]);
                }
                arguments.push(crate_name.to_string());
            }
            ResolvedCargoSource::Path { path } => {
                arguments.extend(["--path".to_owned(), path.display().to_string()]);
            }
        }
        CommandLine::of(Tool::Cargo.program(), arguments).within(cargo_environment(None))
    }

    pub fn refused_destination(&self, output: &CommandOutput) -> Option<PathBuf> {
        match self {
            // 2026-08-06: cargo builds into a temporary directory beside the one it installs to
            // and moves the result over the old binary, naming both paths when that move is
            // denied. Observed on Windows 11 for claude-session.exe and tool-use-statistics.exe.
            DisplacingInvocation::InstallCargoCrate { .. } => {
                [&output.standard_error, &output.standard_output]
                    .into_iter()
                    .find_map(|text| destination_moved_to(text))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberInstall {
    pub source: WorkspaceSource,
    pub crate_name: CrateName,
    pub directory: PathBuf,
}

impl MemberInstall {
    pub fn staging_directory(&self, build_cache: &Path) -> PathBuf {
        self.source
            .clone_name
            .staging_directory_in(build_cache, &self.crate_name)
    }

    pub fn staged_binaries_directory(&self, build_cache: &Path) -> PathBuf {
        self.staging_directory(build_cache).join("bin")
    }

    pub fn command_line(&self, build_cache: &Path) -> CommandLine {
        let arguments = vec![
            "install".to_owned(),
            "--locked".to_owned(),
            "--no-track".to_owned(),
            "--root".to_owned(),
            self.staging_directory(build_cache).display().to_string(),
            "--path".to_owned(),
            self.source
                .directory(build_cache)
                .join(&self.directory)
                .display()
                .to_string(),
        ];
        CommandLine::of(Tool::Cargo.program(), arguments)
            .within(self.source.environment(build_cache))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordUntracking {
    pub specification: String,
    pub binary_files: Vec<String>,
}

impl RecordUntracking {
    pub fn command_line(&self) -> CommandLine {
        CommandLine::of(
            Tool::Cargo.program(),
            vec!["uninstall".to_owned(), self.specification.clone()],
        )
        .within(cargo_environment(None))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSource {
    clone_directory: PathBuf,
    clone_name: CloneName,
    revision: Revision,
}

impl WorkspaceSource {
    pub fn of(clone_directory: PathBuf, revision: Revision) -> Option<Self> {
        Some(Self {
            clone_name: CloneName::of(&clone_directory)?,
            clone_directory,
            revision,
        })
    }

    pub fn clone_directory(&self) -> &Path {
        &self.clone_directory
    }

    pub fn revision(&self) -> &Revision {
        &self.revision
    }

    pub fn directory(&self, build_cache: &Path) -> PathBuf {
        self.clone_name.source_directory_in(build_cache)
    }

    pub fn build_directory(&self, build_cache: &Path) -> PathBuf {
        self.clone_name.build_directory_in(build_cache)
    }

    pub fn environment(&self, build_cache: &Path) -> Vec<(String, String)> {
        cargo_environment(Some(&self.build_directory(build_cache)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBuild<'reading> {
    source: WorkspaceSource,
    reading: &'reading WorkspaceReading,
    members: BTreeSet<CrateName>,
}

impl<'reading> WorkspaceBuild<'reading> {
    pub fn of(
        clone_directory: PathBuf,
        reading: &'reading WorkspaceReading,
        changed: impl IntoIterator<Item = CrateName>,
    ) -> Option<Self> {
        let members: BTreeSet<CrateName> = changed.into_iter().collect();
        if members.is_empty() {
            return None;
        }

        Some(Self {
            source: WorkspaceSource::of(clone_directory, reading.revision.clone())?,
            reading,
            members,
        })
    }

    pub fn source(&self) -> &WorkspaceSource {
        &self.source
    }

    pub fn members(&self) -> &BTreeSet<CrateName> {
        &self.members
    }

    pub fn binaries_by_member(&self) -> impl Iterator<Item = (&CrateName, &BTreeSet<BinaryName>)> {
        self.reading
            .members
            .iter()
            .filter(|(crate_name, _)| self.members.contains(*crate_name))
            .map(|(crate_name, member)| (crate_name, &member.binaries))
    }

    pub fn command_line(&self, build_cache: &Path) -> CommandLine {
        let mut arguments = vec![
            "build".to_owned(),
            "--release".to_owned(),
            "--locked".to_owned(),
            "--keep-going".to_owned(),
            "--message-format=json-render-diagnostics".to_owned(),
        ];
        for member in &self.members {
            arguments.extend(["-p".to_owned(), member.to_string()]);
        }
        CommandLine::of(Tool::Cargo.program(), arguments)
            .within(self.source.environment(build_cache))
    }
}

impl Display for WorkspaceBuild<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let members: Vec<String> = self.members.iter().map(CrateName::to_string).collect();
        write!(
            formatter,
            "{} at {} in {}",
            members.join(", "),
            self.source.revision(),
            self.source.clone_directory().display()
        )
    }
}

fn cargo_environment(build_directory: Option<&Path>) -> Vec<(String, String)> {
    // 2026-08-10: cargo's own libgit2 fetch cannot authenticate to a private GitHub repository on
    // a machine holding its credentials behind `gh auth git-credential`, failing with "no
    // authentication methods succeeded" against a cold cache. The git command line runs that
    // helper and fetches the same revision.
    let mut environment = vec![("CARGO_NET_GIT_FETCH_WITH_CLI".to_owned(), "true".to_owned())];

    if let Some(directory) = build_directory {
        environment.push((
            "CARGO_TARGET_DIR".to_owned(),
            directory.display().to_string(),
        ));
    }

    environment
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplacingInvocation {
    ClaudeMcpServer { server: Box<ClaudeMcpServer> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacementCommands {
    pub free_the_name: CommandLine,
    pub claim_the_name: CommandLine,
}

impl ReplacingInvocation {
    pub fn name(&self) -> &McpServerName {
        match self {
            ReplacingInvocation::ClaudeMcpServer { server } => &server.name,
        }
    }

    pub fn refused_claim(
        &self,
        the_name_was_freed: bool,
        cause: anyhow::Error,
    ) -> anyhow::Result<Replacement> {
        match the_name_was_freed {
            true => Ok(Replacement::RemovedButCouldNotAdd {
                name: self.name().clone(),
                cause,
            }),
            false => Err(cause),
        }
    }

    // 2026-09-13: `claude mcp add` refuses a name it already holds, reporting "MCP server <name>
    // already exists in local config", exiting 1 and leaving the registration unchanged, so the
    // name has to be freed before it can be claimed. `claude mcp remove` exits 0 when it removed
    // something and 1 when nothing was held under that name. Claude Code 2.1.270 on Windows 11.
    pub fn commands(&self) -> ReplacementCommands {
        match self {
            ReplacingInvocation::ClaudeMcpServer { server } => {
                let mut claim_the_name = vec![
                    "mcp".to_owned(),
                    "add".to_owned(),
                    "--scope".to_owned(),
                    server.scope.as_argument().to_owned(),
                    server.name.to_string(),
                ];
                for (key, value) in &server.environment {
                    claim_the_name.push("--env".to_owned());
                    claim_the_name.push(format!("{key}={value}"));
                }
                claim_the_name.push("--".to_owned());
                claim_the_name.push(server.command.clone());
                claim_the_name.extend(server.args.iter().cloned());

                ReplacementCommands {
                    free_the_name: CommandLine::of(
                        Tool::Claude.program(),
                        vec![
                            "mcp".to_owned(),
                            "remove".to_owned(),
                            "--scope".to_owned(),
                            server.scope.as_argument().to_owned(),
                            server.name.to_string(),
                        ],
                    ),
                    claim_the_name: CommandLine::of(Tool::Claude.program(), claim_the_name),
                }
            }
        }
    }
}

fn destination_moved_to(text: &str) -> Option<PathBuf> {
    let (_, refusal) = text.split_once("failed to move ")?;
    let mut quoted = refusal.split('`').skip(1).step_by(2);
    let _source = quoted.next()?;

    quoted.next().map(PathBuf::from)
}

#[cfg(test)]
mod tests;
