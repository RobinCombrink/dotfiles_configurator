use {
    crate::{
        arguments::{RunArguments, Task},
        ending::Ending,
        machine::ReadMachine,
        planned_run::{PlannedRun, ReplaysTheRecordedRun, UnrecordedRun},
        reporting::{RunKind, RunReport},
        repositories_root::repositories_root,
        tool_directory_within,
    },
    anyhow::{Result, anyhow},
    machine_manifest_document::RepositoriesRoot,
    platform::Platform,
    std::path::PathBuf,
};

mod apply;
mod elevated_batch;
mod plan;

pub use {apply::Apply, elevated_batch::ElevatedBatch, plan::Plan};

const FAILED: i32 = 1;

pub struct Surroundings {
    pub home_directory: PathBuf,
    pub tool_directory: PathBuf,
    pub repositories_root: RepositoriesRoot,
}

impl Surroundings {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one read of the home directory, which everything else is handed"
    )]
    pub fn of_this_process() -> Result<Self> {
        let home_directory =
            std::env::home_dir().ok_or_else(|| anyhow!("Could not find the home directory"))?;
        Ok(Self {
            tool_directory: tool_directory_within(&home_directory),
            repositories_root: RepositoriesRoot::try_from(repositories_root(
                Platform::this_machine(),
                &home_directory,
            ))?,
            home_directory,
        })
    }
}

pub trait Subcommand {
    const KIND: RunKind;
    type Ending: Ending;

    fn run(
        self,
        surroundings: &Surroundings,
        report: &RunReport,
    ) -> impl Future<Output = Result<Self::Ending>>;
}

pub async fn status_of<S: Subcommand>(subcommand: S, surroundings: &Surroundings) -> i32 {
    let report = match RunReport::open(&surroundings.tool_directory, S::KIND) {
        Ok(report) => report,
        Err(error) => return failed_with(&error),
    };
    match subcommand.run(surroundings, &report).await {
        Ok(ending) => ending.status(),
        Err(error) => {
            report.note(&format!("{} failed: {error:#}", S::KIND));
            drop(report);
            failed_with(&error)
        }
    }
}

fn resolved_run<Run: ReplaysTheRecordedRun>(
    RunArguments { labels, sources }: RunArguments,
    machine: &impl ReadMachine,
    report: &RunReport,
) -> Result<PlannedRun, UnrecordedRun> {
    let planned = PlannedRun::resolved::<Run>(labels, sources, machine)?;
    report.note(&format!(
        "run for a {} machine on a {} host",
        planned.labels.class, planned.labels.host
    ));
    Ok(planned)
}

pub fn failed_with(error: &anyhow::Error) -> i32 {
    eprintln!("{error:#}");
    FAILED
}

impl Task {
    pub async fn status(self, surroundings: &Surroundings) -> i32 {
        match self {
            Task::Plan(arguments) => status_of(Plan(arguments), surroundings).await,
            Task::Apply(arguments) => status_of(Apply(arguments), surroundings).await,
            Task::ElevatedBatch(arguments) => {
                status_of(ElevatedBatch(arguments), surroundings).await
            }
        }
    }
}

#[cfg(test)]
mod tests;
