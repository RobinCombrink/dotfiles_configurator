use {
    crate::{
        configuration_source::load_desired_state,
        confirmation::{Confirm, ObtainTheNewerBuild, Question},
        convergence::install_release,
        currency::{
            SelfReplacement, own_currency, own_release, own_release_repository, this_build,
        },
        desired_state::DesiredState,
        handover::Handover,
        machine::{Placement, WriteMachine},
        planned_run::PlannedRun,
        reporting::RunReport,
        source_reader::SourceReaders,
    },
    anyhow::{Result, anyhow, bail},
    configuration::Version,
    machine_manifest_document::RepositoriesRoot,
    std::fmt::Display,
};

pub fn still_unreadable_by_the_newest_build(refusal: &impl Display, replaced: &Version) -> String {
    format!(
        "{refusal}
{} replaced {replaced} earlier in this run and cannot read it either, so no release of {} does \
         yet.",
        this_build(),
        own_release_repository()
    )
}

#[derive(Debug)]
pub enum Loaded {
    Read(DesiredState),
    DeclinedTheNewerBuild,
    ObtainedANewerBuild(Handover),
}

// ADR 0019
pub async fn load_after_updating_if_it_must(
    self_replacement: &SelfReplacement,
    applied: &PlannedRun,
    machine: &impl WriteMachine,
    repositories_root: &RepositoriesRoot,
    readers: &SourceReaders,
    report: &RunReport,
    operator: &impl Confirm,
) -> Result<Loaded> {
    let loaded = load_desired_state(
        &applied.sources,
        applied.labels,
        repositories_root,
        machine.home_directory(),
        readers,
    )
    .await;
    let refusal = match loaded {
        Ok(desired_state) => return Ok(Loaded::Read(desired_state)),
        Err(refusal) => refusal,
    };

    if !refusal.is_answered_by_a_newer_build() {
        return Err(refusal.into());
    }

    if let SelfReplacement::Spent { replaced } = self_replacement {
        bail!(
            "{}",
            still_unreadable_by_the_newest_build(&refusal, replaced)
        );
    }

    report.announce(&format!(
        "{refusal}
A newer build from {} can read it, and installing it replaces the one running now.",
        own_release_repository()
    ));

    let Some(yes) = ObtainTheNewerBuild::put_to(operator) else {
        report.announce("Declined. Nothing on this machine was changed.");
        return Ok(Loaded::DeclinedTheNewerBuild);
    };

    obtain_a_newer_build(machine).await?;
    Ok(Loaded::ObtainedANewerBuild(Handover::from(yes)))
}

async fn obtain_a_newer_build(machine: &impl WriteMachine) -> Result<()> {
    let binary = own_currency();
    let released = own_release(machine)
        .await?
        .ok_or_else(|| anyhow!("{} has published no release", binary.repository))?;

    match install_release(&binary, &released, machine).await? {
        Placement::Placed => Ok(()),
        Placement::Stopped(unmoved) => {
            bail!("The newer build could not be installed: {unmoved}")
        }
    }
}

#[cfg(test)]
mod tests;
