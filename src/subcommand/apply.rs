use {
    super::{Subcommand, Surroundings},
    crate::{
        apply_lock::{ApplyLock, Untaken},
        arguments::{ApplyArguments, successor_arguments},
        confirmation::{Asking, Operator},
        convergence::apply::{Enactment, apply},
        currency::own_currency,
        ending::{ApplyEnding, Successor},
        handover::Handover,
        machine::{ReadMachine, local::LocalMachine},
        newer_build::{Loaded, load_after_updating_if_it_must},
        pinned_source::pinned_applying,
        planned_run::{PlannedRun, ReplaysTheRecordedRun},
        prerequisite::{self, SignInCheck, SigningIn},
        reporting::{RunKind, RunReport},
    },
    anyhow::{Context, Result, anyhow},
};

pub struct Apply(pub ApplyArguments);

impl ReplaysTheRecordedRun for Apply {
    const NAMING_NO_MACHINE: &'static str = "An apply naming no machine applies";
}

impl Subcommand for Apply {
    const KIND: RunKind = RunKind::Apply;
    type Ending = ApplyEnding;

    async fn run(self, surroundings: &Surroundings, report: &RunReport) -> Result<ApplyEnding> {
        let Self(arguments) = self;
        let alone = match ApplyLock::taken(&surroundings.tool_directory) {
            Ok(alone) => alone,
            Err(refusal @ Untaken::AnotherApplyIsRunning) => {
                report.announce(&refusal.to_string());
                return Ok(ApplyEnding::DidNothing);
            }
            Err(Untaken::Unacquirable(unacquirable)) => return Err(unacquirable.into()),
        };
        let asking = Asking::of_this_process();
        let operator = match Operator::of(arguments.yes, asking) {
            Ok(operator) => operator,
            Err(refusal) => {
                report.announce(&refusal.to_string());
                return Ok(ApplyEnding::DidNothing);
            }
        };
        let machine = LocalMachine::new(
            report,
            surroundings.home_directory.clone(),
            surroundings.tool_directory.clone(),
        )?;
        let applied = PlannedRun::resolved::<Self>(
            arguments.run.labels,
            arguments.run.sources.clone(),
            &machine,
        )?;
        #[cfg(target_family = "windows")]
        machine.note_the_privileges_it_holds();
        if let Err(unmet) = prerequisite::installed(&machine).await {
            report.announce(&format!("Nothing was applied: {unmet}"));
            return Ok(ApplyEnding::DidNothing);
        }
        let mut check = SignInCheck::made_on(&machine);
        report.announce(check.standings().to_string().trim_end());
        let sources = match pinned_applying(
            &applied.sources,
            &machine,
            &mut check,
            asking,
            &mut |line| report.announce(line),
        )
        .await
        {
            Ok(sources) => sources,
            Err(unmet) => {
                report.announce(&format!("Nothing was applied: {unmet}"));
                return Ok(ApplyEnding::DidNothing);
            }
        };
        let desired_state = match load_after_updating_if_it_must(
            &arguments.self_replacement,
            &sources,
            applied.labels,
            &machine,
            &surroundings.repositories_root,
            report,
            &operator,
        )
        .await?
        {
            Loaded::Read(desired_state) => desired_state,
            Loaded::DeclinedTheNewerBuild => return Ok(ApplyEnding::DidNothing),
            Loaded::ObtainedANewerBuild(handover) => {
                return handed_over(alone, &machine, &arguments, &handover);
            }
        };

        match apply(
            &alone,
            &desired_state,
            &machine,
            report,
            &operator,
            &SigningIn::asking(asking),
            &arguments.self_replacement,
        )
        .await?
        {
            Enactment::Enacted(outcome) => Ok(ApplyEnding::Reached(outcome.convergence())),
            Enactment::Declined(_) => Ok(ApplyEnding::DidNothing),
            Enactment::ReplacedItself { handover, .. } => {
                handed_over(alone, &machine, &arguments, &handover)
            }
        }
    }
}

// ADR 0035
fn handed_over(
    alone: ApplyLock,
    machine: &LocalMachine<'_>,
    arguments: &ApplyArguments,
    handover: &Handover,
) -> Result<ApplyEnding> {
    let installed = own_currency().path_within(&machine.binaries_directory());
    drop(alone);
    let exited = std::process::Command::new(&installed)
        .args(successor_arguments(
            std::env::args_os().skip(1),
            arguments,
            handover,
        ))
        .status()
        .with_context(|| format!("Could not start {} to carry on", installed.display()))?;

    exited
        .code()
        .map(|status| ApplyEnding::HandedOver(Successor { status }))
        .ok_or_else(|| anyhow!("{} ended without an exit status", installed.display()))
}
