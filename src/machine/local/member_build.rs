use {
    crate::{
        machine::{
            Tool, WorkspaceBuild,
            local::{capture, refused, stream},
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
) -> Result<()> {
    let source = build.source_directory(build_cache);
    let clone_directory = build.clone_directory();
    let source_argument = source.display().to_string();

    if source.exists() {
        fs::remove_dir_all(&source)
            .with_context(|| format!("Could not clear {}", source.display()))?;
    }
    git(clone_directory, &["worktree", "prune"], report)?;
    git(
        clone_directory,
        &[
            "worktree",
            "add",
            "--detach",
            &source_argument,
            build.revision().as_ref(),
        ],
        report,
    )?;

    let arguments = build.arguments();
    let built = stream(
        Path::new(Tool::Cargo.program()),
        &arguments,
        &build.environment(build_cache),
        Some(&source),
        report,
    )
    .await
    .and_then(|output| match output.exited.succeeded() {
        true => Ok(()),
        false => Err(refused(Tool::Cargo, &arguments, &output)),
    });
    let removed = git(
        clone_directory,
        &["worktree", "remove", "--force", &source_argument],
        report,
    );

    match (built, removed) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(failure), Ok(())) => Err(failure),
        (Ok(()), Err(unremoved)) => Err(unremoved),
        (Err(failure), Err(unremoved)) => Err(failure.context(format!("{unremoved:#}"))),
    }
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
