use {
    crate::{
        machine::{
            CommandLine, CommandOutput, MemberInstall, Placement, Tool, UnmovedPrograms,
            WorkspaceBuild, WorkspaceSource,
            build_reading::{BuiltBinaries, BuiltMember, WorkspaceBuilt},
            local::{StandardOutput, capture, placed_from, placed_onto, stream_command_line},
        },
        reporting::RunReport,
    },
    anyhow::{Context, Result, bail},
    git_names::Commit,
    std::{
        fs,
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
    match check_out(build.source(), build_cache, report) {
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
    let worktree = check_out(source, build_cache, report).with_context(|| {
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
        false => Err(command_line.failure(&output)),
    });
    let _ = fs::remove_dir_all(&staging);
    built
}

fn check_out(source: &WorkspaceSource, build_cache: &Path, report: &RunReport) -> Result<PathBuf> {
    let worktree = source.directory(build_cache);
    if !worktree.exists() {
        recreate(source, &worktree, report)?;
        return Ok(worktree);
    }

    if let Err(unmovable) = move_to_the_revision(source.revision(), &worktree, report) {
        report.note(&format!(
            "{} is made afresh and its build is cold: {unmovable:#}",
            worktree.display()
        ));
        recreate(source, &worktree, report)?;
    }
    Ok(worktree)
}

fn move_to_the_revision(revision: &Commit, worktree: &Path, report: &RunReport) -> Result<()> {
    // 2026-12-30: git run in a directory holding no `.git` of its own acts on the repository of
    // whichever directory above it has one. git 2.56.1.
    if !worktree.join(".git").is_file() {
        bail!("it is not a worktree");
    }
    let changes = git(worktree, &["status", "--porcelain"], report)?.standard_output;
    if !changes.is_empty() {
        bail!("it holds changes nothing committed: {}", changes.trim_end());
    }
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
            false => Some(command_line.failure(&output)),
        },
    })
}

fn git(directory: &Path, arguments: &[&str], report: &RunReport) -> Result<CommandOutput> {
    let arguments: Vec<String> = ["-C".to_owned(), directory.display().to_string()]
        .into_iter()
        .chain(arguments.iter().map(|argument| (*argument).to_owned()))
        .collect();
    let command_line = CommandLine::of(Tool::Git.program(), arguments);
    let output = capture(
        Path::new(command_line.program),
        &command_line.arguments,
        report,
    )?;

    match output.exited.succeeded() {
        true => Ok(output),
        false => Err(command_line.failure(&output)),
    }
}
