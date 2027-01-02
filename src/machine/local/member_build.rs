use {
    crate::{
        machine::{
            CommandLine, CommandOutput, MemberInstall, Placement, Tool, UnmovedPrograms,
            WorkspaceBuild, WorkspaceSource,
            build_reading::{BuiltBinaries, BuiltMember, WorkspaceBuilt},
            local::{
                StandardOutput, capture, git_arguments, placed_from, placed_onto,
                stream_command_line,
            },
        },
        reporting::RunReport,
    },
    anyhow::{Context, Result},
    git_names::Commit,
    std::{
        fs, io,
        path::{Path, PathBuf},
    },
};

const WHY_THE_WORKTREE_IS_LOCKED: &str =
    "dotfiles_configurator builds this repository's members here";

// ADR 0060
pub async fn build(
    build: &WorkspaceBuild<'_>,
    build_cache: &Path,
    report: &RunReport,
) -> WorkspaceBuilt {
    match check_out_with_git(build.source(), build_cache, report) {
        Ok(worktree) => run_cargo(build, &worktree, build_cache, report)
            .await
            .unwrap_or_else(WorkspaceBuilt::nothing),
        Err(failure) => WorkspaceBuilt::nothing(failure),
    }
}

pub fn place(
    built: &BuiltMember,
    cargo_binaries_directory: &Path,
) -> Result<Placement<UnmovedPrograms>> {
    placed_onto(cargo_binaries_directory, &built.binaries)
}

// ADR 0060
pub async fn install(
    install: &MemberInstall,
    build_cache: &Path,
    cargo_binaries_directory: &Path,
    report: &RunReport,
) -> Result<Placement<UnmovedPrograms>> {
    install_from_the_worktree(install, build_cache, cargo_binaries_directory, report)
        .await
        .with_context(|| {
            format!(
                "{} could not be installed from {}",
                install.crate_name, install.source
            )
        })
}

async fn install_from_the_worktree(
    install: &MemberInstall,
    build_cache: &Path,
    cargo_binaries_directory: &Path,
    report: &RunReport,
) -> Result<Placement<UnmovedPrograms>> {
    let source = &install.source;
    let worktree = check_out_with_git(source, build_cache, report).with_context(|| {
        format!(
            "{} could not be put at {}",
            source.directory(build_cache).display(),
            source.revision()
        )
    })?;
    let staging = install.staging_directory(build_cache);
    // 2026-11-10: `cargo install --no-track --root <staging>` writes only the built binaries,
    // into `<staging>\bin`, and records nothing; run again over them it refuses with "binary
    // `<name>.exe` already exists in destination" and exits 101. cargo 1.99.1 on Windows 11.
    if staging.exists() {
        fs::remove_dir_all(&staging)
            .with_context(|| format!("Could not clear {}", staging.display()))?;
    }

    let command_line = install.command_line(build_cache);
    let built = stream_command_line(
        &command_line,
        Some(&worktree),
        StandardOutput::Shown,
        report,
    )
    .await
    .and_then(|output| match output.exited.succeeded() {
        true => placed_from(
            &install.staged_binaries_directory(build_cache),
            cargo_binaries_directory,
        ),
        false => Err(output.failure_of(&command_line)),
    });
    let _ = fs::remove_dir_all(&staging);
    built
}

#[derive(Debug)]
enum WorktreeStanding {
    Absent,
    NotThisClones,
    HoldingChanges(String),
    Clean,
    Unread(anyhow::Error),
}

trait WorktreeStandings {
    fn standing_of(&self, worktree: &Path) -> WorktreeStanding;
}

struct StandingsAskedOfGit<'run> {
    clone_directory: &'run Path,
    report: &'run RunReport,
}

impl WorktreeStandings for StandingsAskedOfGit<'_> {
    fn standing_of(&self, worktree: &Path) -> WorktreeStanding {
        self.read(worktree).unwrap_or_else(WorktreeStanding::Unread)
    }
}

impl StandingsAskedOfGit<'_> {
    fn read(&self, worktree: &Path) -> Result<WorktreeStanding> {
        if !worktree.try_exists()? {
            return Ok(WorktreeStanding::Absent);
        }
        if !self.is_of_this_clone(worktree)? {
            return Ok(WorktreeStanding::NotThisClones);
        }
        let changes = git(worktree, &["status", "--porcelain"], self.report)?.standard_output;
        Ok(match changes.is_empty() {
            true => WorktreeStanding::Clean,
            false => WorktreeStanding::HoldingChanges(changes.trim_end().to_owned()),
        })
    }

    fn is_of_this_clone(&self, worktree: &Path) -> Result<bool> {
        // 2026-12-30: git run in a directory holding no `.git` of its own acts on the repository
        // of whichever directory above it has one. git 2.56.1.
        let pointer = worktree.join(".git");
        if !if_present(fs::metadata(&pointer))?.is_some_and(|found| found.is_file()) {
            return Ok(false);
        }
        let pointing = fs::read_to_string(&pointer)
            .with_context(|| format!("Could not read {}", pointer.display()))?;
        let named = pointing
            .strip_prefix("gitdir: ")
            .with_context(|| format!("{} names no git directory", pointer.display()))?;
        let named = worktree.join(named.trim_end());
        let Some(git_directory) = if_present(fs::canonicalize(&named))
            .with_context(|| format!("Could not read {}", named.display()))?
        else {
            return Ok(false);
        };

        let shared = git(
            self.clone_directory,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            self.report,
        )?
        .standard_output;
        let worktrees = Path::new(shared.trim_end()).join("worktrees");
        let this_clones = if_present(fs::canonicalize(&worktrees))
            .with_context(|| format!("Could not read {}", worktrees.display()))?;
        Ok(this_clones.as_deref() == git_directory.parent())
    }
}

fn if_present<Found>(read: io::Result<Found>) -> io::Result<Option<Found>> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Preparation {
    Add,
    MakeAfresh { because: String },
    Move,
}

fn preparation_of(standing: WorktreeStanding) -> Result<Preparation> {
    match standing {
        WorktreeStanding::Absent => Ok(Preparation::Add),
        WorktreeStanding::NotThisClones => Ok(Preparation::MakeAfresh {
            because: "it is not a worktree of this clone".to_owned(),
        }),
        WorktreeStanding::HoldingChanges(changes) => Ok(Preparation::MakeAfresh {
            because: format!("it holds changes nothing committed: {changes}"),
        }),
        WorktreeStanding::Clean => Ok(Preparation::Move),
        WorktreeStanding::Unread(cause) => Err(cause),
    }
}

fn check_out_with_git(
    source: &WorkspaceSource,
    build_cache: &Path,
    report: &RunReport,
) -> Result<PathBuf> {
    let standings = StandingsAskedOfGit {
        clone_directory: source.clone_directory(),
        report,
    };
    check_out(source, &standings, build_cache, report)
}

fn check_out(
    source: &WorkspaceSource,
    standings: &impl WorktreeStandings,
    build_cache: &Path,
    report: &RunReport,
) -> Result<PathBuf> {
    let worktree = source.directory(build_cache);
    let preparation = preparation_of(standings.standing_of(&worktree)).with_context(|| {
        format!(
            "{} could not be read and is left as it is",
            worktree.display()
        )
    })?;
    match preparation {
        Preparation::Add => recreate(source, &worktree, report)?,
        Preparation::MakeAfresh { because } => {
            report.note(&format!(
                "{} is made afresh and its build is cold: {because}",
                worktree.display()
            ));
            recreate(source, &worktree, report)?;
        }
        Preparation::Move => move_to_the_revision(source.revision(), &worktree, report)?,
    }
    Ok(worktree)
}

fn move_to_the_revision(revision: &Commit, worktree: &Path, report: &RunReport) -> Result<()> {
    git(
        worktree,
        &["checkout", "--detach", revision.as_str()],
        report,
    )?;

    let lock = git(worktree, &["rev-parse", "--git-path", "locked"], report)?.standard_output;
    if worktree.join(lock.trim_end()).exists() {
        return Ok(());
    }
    git(
        worktree,
        &[
            "worktree",
            "lock",
            "--reason",
            WHY_THE_WORKTREE_IS_LOCKED,
            &worktree.display().to_string(),
        ],
        report,
    )?;
    Ok(())
}

fn recreate(source: &WorkspaceSource, worktree: &Path, report: &RunReport) -> Result<()> {
    let clone_directory = source.clone_directory();
    let worktree_argument = worktree.display().to_string();
    if worktree.exists() {
        fs::remove_dir_all(worktree)
            .with_context(|| format!("Could not clear {}", worktree.display()))?;
    }

    // 2026-12-30: `git worktree remove` takes `--force` twice for a locked worktree, accepts one
    // whose directory is already gone, and refuses a path that is no worktree of this repository.
    // `git worktree prune` keeps a locked one. git 2.56.1.
    let forgotten = git(
        clone_directory,
        &[
            "worktree",
            "remove",
            "--force",
            "--force",
            &worktree_argument,
        ],
        report,
    );
    git(clone_directory, &["worktree", "prune"], report)?;
    let added = git(
        clone_directory,
        &[
            "worktree",
            "add",
            "--detach",
            "--lock",
            "--reason",
            WHY_THE_WORKTREE_IS_LOCKED,
            &worktree_argument,
            source.revision().as_str(),
        ],
        report,
    );
    match (added, forgotten) {
        (Ok(_), _) => Ok(()),
        (Err(failure), Ok(_)) => Err(failure),
        (Err(failure), Err(unforgotten)) => Err(failure.context(format!("{unforgotten:#}"))),
    }
}

async fn run_cargo(
    build: &WorkspaceBuild<'_>,
    worktree: &Path,
    build_cache: &Path,
    report: &RunReport,
) -> Result<WorkspaceBuilt> {
    let command_line = build.command_line(build_cache);
    let mut output = stream_command_line(
        &command_line,
        Some(worktree),
        StandardOutput::ReadByTheCaller,
        report,
    )
    .await?;

    let members = BuiltBinaries::read(&output.standard_output)?.members_of(build);
    output.standard_output.clear();
    Ok(WorkspaceBuilt {
        members,
        unfinished: match output.exited.succeeded() {
            true => None,
            false => Some(output.failure_of(&command_line)),
        },
    })
}

fn git(directory: &Path, arguments: &[&str], report: &RunReport) -> Result<CommandOutput> {
    let command_line = CommandLine::of(Tool::Git.program(), git_arguments(directory, arguments));
    let output = capture(
        Path::new(command_line.program),
        &command_line.arguments,
        report,
    )?;

    match output.exited.succeeded() {
        true => Ok(output),
        false => Err(output.failure_of(&command_line)),
    }
}

#[cfg(test)]
mod tests;
