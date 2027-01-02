use {
    crate::machine::{
        CommandLine, CommandOutput, Exited, Placement, invocation::without_terminal_prompts,
    },
    anyhow::Result,
    configuration::{
        DartPackage, DartSource, DotnetToolId, DotnetToolVersion, FlutterVersion, PackageCurrency,
        PythonInterpreter, Tool, UvToolName, UvToolVersion, WingetPackageId, WingetVersion,
    },
    std::{convert::Infallible, path::PathBuf},
};

pub trait PackageCommand {
    type Obstacle;

    fn command_line(&self) -> CommandLine;

    fn refusal(&self, output: &CommandOutput) -> Option<Refusal<Self::Obstacle>>;

    fn placement(
        &self,
        output: &CommandOutput,
        already_holds_the_copy: impl FnOnce(&RefusedCopy) -> Result<bool>,
    ) -> Result<Placement<Self::Obstacle>> {
        if output.exited.succeeded() {
            return Ok(Placement::Placed);
        }

        match self.refusal(output) {
            None => Err(output.failure_of(&self.command_line())),
            Some(Refusal::Stopped(obstacle)) => Ok(Placement::Stopped(obstacle)),
            Some(Refusal::StoppedUnlessAlreadyCopied { copy, obstacle }) => {
                match already_holds_the_copy(&copy)? {
                    true => Ok(Placement::Placed),
                    false => Ok(Placement::Stopped(obstacle)),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal<Obstacle> {
    Stopped(Obstacle),
    StoppedUnlessAlreadyCopied {
        copy: RefusedCopy,
        obstacle: Obstacle,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedCopy {
    pub source: PathBuf,
    pub destination: PathBuf,
}

pub fn updating_winget_sources() -> CommandLine {
    CommandLine::of(
        Tool::Winget.program(),
        vec!["source".to_owned(), "update".to_owned()],
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WingetCommand {
    Install {
        id: WingetPackageId,
        version: PackageCurrency<WingetVersion>,
    },
    Upgrade {
        id: WingetPackageId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WingetObstacle {
    #[error("in use: {0}")]
    InUse(String),
    #[error("its publisher upgrades it rather than winget")]
    UpgradedByItsPublisher,
}

// 2026-10-06: `winget upgrade --id mvdan.shfmt --exact --silent` with shfmt.exe running exited
// 0x8A150052, printing `remove: Access is denied.: "<path of shfmt.exe>"`, and left the running
// process and the installed version as they were; the same upgrade with nothing running exited 0.
// winget v1.29.380 on Windows 11.
const WINGET_PORTABLE_INSTALL_FAILED: i32 = 0x8A15_0052_u32.cast_signed();
const ACCESS_DENIED: &str = "Access is denied";

// 2026-10-06: `winget error` names 0x8A150101 APPINSTALLER_CLI_ERROR_INSTALL_PACKAGE_IN_USE and
// 0x8A150111 APPINSTALLER_CLI_ERROR_INSTALL_PACKAGE_IN_USE_BY_APPLICATION. winget v1.29.380.
const WINGET_PACKAGE_IN_USE: [i32; 2] =
    [0x8A15_0101_u32.cast_signed(), 0x8A15_0111_u32.cast_signed()];

const WINGET_REFUSES_TO_UPGRADE: &str = "cannot be upgraded using winget";

impl PackageCommand for WingetCommand {
    type Obstacle = WingetObstacle;

    fn command_line(&self) -> CommandLine {
        let arguments = match self {
            WingetCommand::Install { id, version } => {
                let mut arguments = vec![
                    "install".to_owned(),
                    "--exact".to_owned(),
                    "--id".to_owned(),
                    id.to_string(),
                ];
                if let PackageCurrency::Exactly(version) = version {
                    arguments.extend([
                        "--version".to_owned(),
                        version.to_string(),
                        "--force".to_owned(),
                    ]);
                }
                arguments.extend([
                    "--accept-package-agreements".to_owned(),
                    "--accept-source-agreements".to_owned(),
                    "--disable-interactivity".to_owned(),
                ]);
                arguments
            }
            WingetCommand::Upgrade { id } => vec![
                "upgrade".to_owned(),
                "--id".to_owned(),
                id.to_string(),
                "--exact".to_owned(),
                "--silent".to_owned(),
                "--disable-interactivity".to_owned(),
                "--accept-package-agreements".to_owned(),
            ],
        };
        CommandLine::of(Tool::Winget.program(), arguments)
    }

    fn refusal(&self, output: &CommandOutput) -> Option<Refusal<WingetObstacle>> {
        let said = format!("{}\n{}", output.standard_output, output.standard_error);
        if said.to_lowercase().contains(WINGET_REFUSES_TO_UPGRADE) {
            return Some(Refusal::Stopped(WingetObstacle::UpgradedByItsPublisher));
        }

        let Exited::Code(code) = output.exited else {
            return None;
        };
        if WINGET_PACKAGE_IN_USE.contains(&code) {
            return Some(Refusal::Stopped(WingetObstacle::InUse(format!(
                "winget {}: {}",
                output.exited,
                last_line_of(&said)
            ))));
        }
        if code == WINGET_PORTABLE_INSTALL_FAILED {
            return said
                .lines()
                .find(|line| line.contains(ACCESS_DENIED))
                .map(|line| Refusal::Stopped(WingetObstacle::InUse(line.trim().to_owned())));
        }
        None
    }
}

fn last_line_of(said: &str) -> &str {
    said.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UvCommand {
    Install {
        name: UvToolName,
        python: Option<PythonInterpreter>,
        version: PackageCurrency<UvToolVersion>,
    },
    Upgrade {
        name: UvToolName,
    },
    ReinstallAtLatest {
        name: UvToolName,
        python: Option<PythonInterpreter>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UvObstacle {
    #[error("{} is being executed", .0.display())]
    LauncherRunning(PathBuf),
    #[error("in use: {0}")]
    EnvironmentInUse(String),
}

// 2026-10-07: `uv tool install black@latest` with black.exe running exited 2, printing "error:
// failed to remove directory `<tool directory>\black\Scripts`: Access is denied. (os error 5)",
// after which `uv tool list` could not find black in its environment until a later install with
// nothing running restored it. uv 0.10.12 on Windows 11.
const UV_ENVIRONMENT_IN_USE: &str = "failed to remove directory";

const COPY_REFUSAL: &str = "failed to copy file from ";
const SHARING_VIOLATION: &str = "(os error 32)";

impl PackageCommand for UvCommand {
    type Obstacle = UvObstacle;

    fn command_line(&self) -> CommandLine {
        let arguments = match self {
            // 2026-10-06: `uv tool install cowsay==6.0` over cowsay 6.1, and `cowsay==6.1` over
            // 6.0, each replaced the installed version and exited 0. uv 0.10.12 on Windows 11.
            UvCommand::Install {
                name,
                python,
                version,
            } => {
                let specification = match version {
                    PackageCurrency::Latest => name.to_string(),
                    PackageCurrency::Exactly(version) => format!("{name}=={version}"),
                };
                installing_with(python.as_ref(), specification)
            }
            UvCommand::Upgrade { name } => {
                vec!["tool".to_owned(), "upgrade".to_owned(), name.to_string()]
            }
            // 2026-10-07: `uv tool install black@latest` over `black==24.1.0` installed the
            // newest black and dropped the pin, keeping the interpreter the environment was built
            // with, where `uv tool upgrade` answered "Nothing to upgrade". uv 0.10.12 on Windows 11.
            UvCommand::ReinstallAtLatest { name, python } => {
                installing_with(python.as_ref(), format!("{name}@latest"))
            }
        };
        CommandLine::of(Tool::Uv.program(), arguments)
    }

    fn refusal(&self, output: &CommandOutput) -> Option<Refusal<UvObstacle>> {
        self.environment_in_use(output).or_else(|| {
            output
                .standard_error
                .lines()
                .find_map(copy_refused_by_a_running_image)
                .map(|copy| Refusal::StoppedUnlessAlreadyCopied {
                    obstacle: UvObstacle::LauncherRunning(copy.destination.clone()),
                    copy,
                })
        })
    }
}

impl UvCommand {
    fn environment_in_use(&self, output: &CommandOutput) -> Option<Refusal<UvObstacle>> {
        match self {
            UvCommand::Install { .. } | UvCommand::Upgrade { .. } => None,
            UvCommand::ReinstallAtLatest { .. } => output
                .standard_error
                .lines()
                .find(|line| line.contains(UV_ENVIRONMENT_IN_USE) && line.contains(ACCESS_DENIED))
                .map(|line| Refusal::Stopped(UvObstacle::EnvironmentInUse(line.trim().to_owned()))),
        }
    }
}

fn installing_with(python: Option<&PythonInterpreter>, specification: String) -> Vec<String> {
    let mut arguments = vec!["tool".to_owned(), "install".to_owned()];
    if let Some(python) = python {
        arguments.extend(["--python".to_owned(), python.to_string()]);
    }
    arguments.push(specification);
    arguments
}

// 2026-09-25: uv upgrades a tool's environment and then copies each executable from the
// environment into its bin directory. A copy over an executable that is running fails with
// os error 32, naming both paths, after the environment has already been upgraded; the
// running launcher cannot be renamed aside either. uv 0.10.12 on Windows 11.
fn copy_refused_by_a_running_image(line: &str) -> Option<RefusedCopy> {
    if !line.trim_end().ends_with(SHARING_VIOLATION) {
        return None;
    }
    let (_, refusal) = line.split_once(COPY_REFUSAL)?;
    let (source, remainder) = refusal.split_once(" to ")?;
    let (destination, _) = remainder.split_once(": ")?;

    Some(RefusedCopy {
        source: PathBuf::from(source),
        destination: PathBuf::from(destination),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DartInstall {
    pub package: DartPackage,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("in use: {reported}")]
pub struct DartBundleInUse {
    pub reported: String,
}

// 2026-10-07: `dart install dhttpd --overwrite` with dhttpd.exe running exited 255, printing
// "Deletion failed. The application might be in use." on its standard error after it had already
// deleted the package's bin shim. Dart 3.11.1 on Windows 11.
const DART_BUNDLE_IN_USE: &str = "The application might be in use.";

fn yaml_text(text: &impl std::fmt::Display) -> String {
    format!("'{}'", text.to_string().replace('\'', "''"))
}

impl PackageCommand for DartInstall {
    type Obstacle = DartBundleInUse;

    fn command_line(&self) -> CommandLine {
        let DartSource::Git {
            url,
            path,
            reference,
        } = &self.package.source;
        let arguments = vec![
            "install".to_owned(),
            format!(
                "{}@{{git: {{url: {}, path: {}, ref: {}}}}}",
                self.package.name,
                yaml_text(url),
                yaml_text(path),
                yaml_text(reference)
            ),
            "--overwrite".to_owned(),
        ];
        CommandLine::of(Tool::Dart.program(), arguments).within(without_terminal_prompts())
    }

    fn refusal(&self, output: &CommandOutput) -> Option<Refusal<DartBundleInUse>> {
        [&output.standard_error, &output.standard_output]
            .into_iter()
            .flat_map(|said| said.lines())
            .find(|line| line.contains(DART_BUNDLE_IN_USE))
            .map(|line| {
                Refusal::Stopped(DartBundleInUse {
                    reported: line.trim().to_owned(),
                })
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DotnetToolUpdate {
    pub id: DotnetToolId,
    pub version: PackageCurrency<DotnetToolVersion>,
}

impl PackageCommand for DotnetToolUpdate {
    type Obstacle = Infallible;

    // 2026-11-23: `dotnet tool update` installed a tool it did not hold, and moved one it held up
    // to the newest version or to the one `--version` named; a lower version than the one
    // installed it refused with exit 1 unless `--allow-downgrade` was passed. .NET SDK 10.0.102 on
    // Windows 11.
    fn command_line(&self) -> CommandLine {
        let mut arguments = vec![
            "tool".to_owned(),
            "update".to_owned(),
            "--global".to_owned(),
            self.id.to_string(),
        ];
        if let PackageCurrency::Exactly(version) = &self.version {
            arguments.extend([
                "--version".to_owned(),
                version.to_string(),
                "--allow-downgrade".to_owned(),
            ]);
        }
        CommandLine::of(Tool::Dotnet.program(), arguments)
    }

    fn refusal(&self, _output: &CommandOutput) -> Option<Refusal<Infallible>> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FvmCommand {
    Install { version: FlutterVersion },
    MakeGlobal { version: FlutterVersion },
}

impl PackageCommand for FvmCommand {
    type Obstacle = Infallible;

    fn command_line(&self) -> CommandLine {
        let arguments = match self {
            // 2026-12-30: `fvm install 3.50.4 --setup` with no standard input downloaded and set
            // up the release in 2 min 24 s and asked nothing; over the same release already set
            // up it exited 0. fvm 4.4.1 on Windows 11.
            FvmCommand::Install { version } => vec![
                "install".to_owned(),
                version.to_string(),
                "--setup".to_owned(),
            ],
            // 2026-12-30: exited 0 having moved the link, though it warned that the search path
            // names another Flutter. fvm 4.4.1 on Windows 11.
            FvmCommand::MakeGlobal { version } => {
                vec!["global".to_owned(), version.to_string()]
            }
        };
        CommandLine::of(Tool::Fvm.program(), arguments)
    }

    fn refusal(&self, _output: &CommandOutput) -> Option<Refusal<Infallible>> {
        None
    }
}

#[cfg(test)]
mod tests;
