use {
    crate::{
        machine::{
            Placement, Tool, WorkspaceBuild,
            build_reading::{BuiltBinaries, BuiltMember, WorkspaceBuilt},
            local::{StandardOutput, capture, placed_onto, refused, stream},
        },
        reporting::RunReport,
    },
    anyhow::{Context, Result},
    std::{fs, path::Path},
};

pub async fn build(
    build: &WorkspaceBuild<'_>,
    build_cache: &Path,
    report: &RunReport,
) -> WorkspaceBuilt {
    let source = build.source_directory(build_cache);
    if let Err(failure) = check_out(build, &source, report) {
        return WorkspaceBuilt::nothing(failure);
    }

    let mut built = run_cargo(build, &source, build_cache, report)
        .await
        .unwrap_or_else(WorkspaceBuilt::nothing);
    let removed = git(
        build.clone_directory(),
        &[
            "worktree",
            "remove",
            "--force",
            &source.display().to_string(),
        ],
        report,
    );
    if let Err(unremoved) = removed {
        built.unfinished = Some(match built.unfinished {
            Some(failure) => failure.context(format!("{unremoved:#}")),
            None => unremoved,
        });
    }
    built
}

pub fn place(built: &BuiltMember, cargo_binaries_directory: &Path) -> Result<Placement> {
    placed_onto(cargo_binaries_directory, &built.binaries)
}

fn check_out(build: &WorkspaceBuild<'_>, source: &Path, report: &RunReport) -> Result<()> {
    let clone_directory = build.clone_directory();
    if source.exists() {
        fs::remove_dir_all(source)
            .with_context(|| format!("Could not clear {}", source.display()))?;
    }
    git(clone_directory, &["worktree", "prune"], report)?;
    git(
        clone_directory,
        &[
            "worktree",
            "add",
            "--detach",
            &source.display().to_string(),
            build.revision().as_ref(),
        ],
        report,
    )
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

fn git(directory: &Path, arguments: &[&str], report: &RunReport) -> Result<()> {
    let arguments: Vec<String> = ["-C".to_owned(), directory.display().to_string()]
        .into_iter()
        .chain(arguments.iter().map(|argument| (*argument).to_owned()))
        .collect();
    let output = capture(Path::new(Tool::Git.program()), &arguments, report)?;

    match output.exited.succeeded() {
        true => Ok(()),
        false => Err(refused(Tool::Git, &arguments, &output)),
    }
}
