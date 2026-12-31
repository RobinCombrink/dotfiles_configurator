use {
    super::{Subcommand, Surroundings},
    crate::{
        arguments::RunArguments,
        configuration_source::load_desired_state,
        convergence::plan,
        ending::Convergence,
        machine::local::LocalMachine,
        pinned_source::{PlannedSources, pinned_planning},
        planned_run::{PlannedRun, ReplaysTheRecordedRun},
        prerequisite::{self, SignInCheck},
        reporting::{RunKind, RunReport},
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
        if let Err(absent) = prerequisite::present(&machine) {
            println!("  {absent}\n");
            return Ok(Convergence::Unconverged);
        }
        let mut check = SignInCheck::made_on(&machine);
        let standings = check.standings();
        print!("{standings}");
        let sources = match pinned_planning(&planned.sources, &machine, &mut check).await? {
            PlannedSources::Pinned(sources) => sources,
            PlannedSources::SignInFirst(sign_ins) => {
                for sign_in in sign_ins {
                    println!("  {sign_in}");
                }
                println!();
                return Ok(Convergence::Unconverged);
            }
        };
        let desired_state = load_desired_state(
            &sources,
            planned.labels,
            &surroundings.repositories_root,
            &surroundings.home_directory,
        )
        .await?;
        let (change_set, _) = plan(&desired_state, &machine, report, &standings).await?;
        println!("{change_set}");
        Ok(standings.convergence_of_a_plan(&change_set))
    }
}
