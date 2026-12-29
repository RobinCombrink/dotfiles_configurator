use {
    crate::{
        machine::{
            CommandOutput, Placement, Tool, WorkspaceBuild,
            build_reading::{BuiltBinaries, BuiltMember, WorkspaceBuilt},
            local::{StandardOutput, capture, placed_onto, refused, stream},
        },
        reporting::RunReport,
    },
    anyhow::{Context, Result, bail},
    std::{fs, path::Path},
};

const WHY_THE_WORKTREE_IS_LOCKED: &str =
    "dotfiles_configurator builds this repository's members here";

// ADR 0060
pub async fn build(
    build: &WorkspaceBuild<'_>,
    build_cache: &Path,
    report: &RunReport,
) -> WorkspaceBuilt {
    let source = build.source_directory(build_cache);
    if let Err(failure) = check_out(build, &source, report) {
        return WorkspaceBuilt::nothing(failure);
    }

    run_cargo(build, &source, build_cache, report)
        .await
        .unwrap_or_else(WorkspaceBuilt::nothing)
}

pub fn place(built: &BuiltMember, cargo_binaries_directory: &Path) -> Result<Placement> {
    placed_onto(cargo_binaries_directory, &built.binaries)
}

fn check_out(build: &WorkspaceBuild<'_>, source: &Path, report: &RunReport) -> Result<()> {
    if !source.exists() {
        return recreate(build, source, report);
    }

    let Err(unmovable) = move_to_the_revision(build, source, report) else {
        return Ok(());
    };
    report.note(&format!(
        "{} is made afresh and its build is cold: {unmovable:#}",
        source.display()
    ));
    recreate(build, source, report)
}

fn move_to_the_revision(
    build: &WorkspaceBuild<'_>,
    source: &Path,
    report: &RunReport,
) -> Result<()> {
    // 2026-12-30: git run in a directory holding no `.git` of its own acts on the repository of
    // whichever directory above it has one. git 2.56.1.
    if !source.join(".git").is_file() {
        bail!("it is not a worktree");
    }
    let changes = git(source, &["status", "--porcelain"], report)?.standard_output;
    if !changes.is_empty() {
        bail!("it holds changes nothing committed: {}", changes.trim_end());
    }
    git(
        source,
        &["checkout", "--detach", build.revision().as_ref()],
        report,
    )?;

    let lock = git(source, &["rev-parse", "--git-path", "locked"], report)?.standard_output;
    if source.join(lock.trim_end()).exists() {
        return Ok(());
    }
    git(
        source,
        &[
            "worktree",
            "lock",
            "--reason",
            WHY_THE_WORKTREE_IS_LOCKED,
            &source.display().to_string(),
        ],
        report,
    )?;
    Ok(())
}

fn recreate(build: &WorkspaceBuild<'_>, source: &Path, report: &RunReport) -> Result<()> {
    let clone_directory = build.clone_directory();
    let source_argument = source.display().to_string();
    if source.exists() {
        fs::remove_dir_all(source)
            .with_context(|| format!("Could not clear {}", source.display()))?;
    }

    // 2026-12-30: `git worktree remove` takes `--force` twice for a locked worktree, accepts one
    // whose directory is already gone, and refuses a path that is no worktree of this repository.
    // `git worktree prune` keeps a locked one. git 2.56.1.
    let forgotten = git(
        clone_directory,
        &["worktree", "remove", "--force", "--force", &source_argument],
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
            &source_argument,
            build.revision().as_ref(),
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
    source: &Path,
    build_cache: &Path,
    report: &RunReport,
) -> Result<WorkspaceBuilt> {
    let arguments = build.arguments();
    let mut output = stream(
        Path::new(Tool::Cargo.program()),
        &arguments,
        &build.environment(build_cache),
        Some(source),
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
            false => Some(refused(Tool::Cargo, &arguments, &output)),
        },
    })
}

fn git(directory: &Path, arguments: &[&str], report: &RunReport) -> Result<CommandOutput> {
    let arguments: Vec<String> = ["-C".to_owned(), directory.display().to_string()]
        .into_iter()
        .chain(arguments.iter().map(|argument| (*argument).to_owned()))
        .collect();
    let output = capture(Path::new(Tool::Git.program()), &arguments, report)?;

    match output.exited.succeeded() {
        true => Ok(output),
        false => Err(refused(Tool::Git, &arguments, &output)),
    }
}
