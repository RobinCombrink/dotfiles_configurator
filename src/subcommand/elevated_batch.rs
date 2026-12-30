use {
    super::{Subcommand, Surroundings},
    crate::{
        arguments::ElevatedBatchArguments,
        ending::ResultsWritten,
        machine::local::elevation,
        reporting::{RunKind, RunReport},
    },
    anyhow::Result,
};

pub struct ElevatedBatch(pub ElevatedBatchArguments);

impl Subcommand for ElevatedBatch {
    const KIND: RunKind = RunKind::Elevated;
    type Ending = ResultsWritten;

    async fn run(self, _: &Surroundings, report: &RunReport) -> Result<ResultsWritten> {
        let Self(arguments) = self;
        elevation::perform(arguments.batch, &arguments.results, report).await?;
        Ok(ResultsWritten)
    }
}
