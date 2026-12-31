use {
    super::{Subcommand, Surroundings},
    crate::{
        arguments::RunArguments,
        configuration_source::load_desired_state,
        convergence::plan,
        ending::Convergence,
        machine::local::LocalMachine,
        planned_run::{PlannedRun, ReplaysTheRecordedRun},
        prerequisite::{self, Prerequisites},
        reporting::{RunKind, RunReport},
        source_reader::{PlannedReaders, readers_planning},
    },
    anyhow::Result,
};

pub struct Plan(pub RunArguments);

impl ReplaysTheRecordedRun for Plan {
    const NAMING_NO_MACHINE: &'static str = "A plan naming no machine plans";
}

impl Subcommand for Plan {
    const KIND: RunKind = RunKind::Plan;
    type Ending = Convergence;

    async fn run(self, surroundings: &Surroundings, report: &RunReport) -> Result<Convergence> {
        let Self(arguments) = self;
        let machine = LocalMachine::new(
            report,
            surroundings.home_directory.clone(),
            surroundings.tool_directory.clone(),
        )?;
        let planned = PlannedRun::resolved::<Self>(arguments.labels, arguments.sources, &machine)?;
        let prerequisites = prerequisite::assessed(&machine)?;
        print!("{prerequisites}");
        if let Prerequisites::GhAbsent { .. } = prerequisites {
            println!();
            return Ok(Convergence::Unconverged);
        }
        let readers = match readers_planning(&planned.sources, &machine).await? {
            PlannedReaders::Ready(readers) => readers,
            PlannedReaders::SignInFirst(sign_ins) => {
                for sign_in in sign_ins {
                    println!("  {sign_in}");
                }
                println!();
                return Ok(Convergence::Unconverged);
            }
        };
        let desired_state = load_desired_state(
            &planned.sources,
            planned.labels,
            &surroundings.repositories_root,
            &surroundings.home_directory,
            &readers,
        )
        .await?;
        let (change_set, _) = plan(&desired_state, &machine, report).await?;
        println!("{change_set}");
        Ok(prerequisites.convergence_of_a_plan(&change_set))
    }
}
