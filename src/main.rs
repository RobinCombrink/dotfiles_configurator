use {
    anyhow::{Context, Result, anyhow},
    dotfiles_configurator::{
        apply_lock::{ApplyLock, Untaken},
        arguments::{Arguments, CarriedAnswer, Task, successor_arguments},
        conclusion::Conclusion,
        configuration_source::load_desired_state,
        confirmation::{Asking, Operator},
        convergence::{
            apply::{Enactment, apply},
            plan,
        },
        currency::{SelfReplacement, own_currency},
        github::GitHubAccess,
        machine::{
            ReadMachine,
            local::{LocalMachine, elevation},
        },
        newer_build::{Loaded, load_after_updating_if_it_must},
        planned_run::{PlannedRun, ResolvingRun},
        prerequisite::{self, Prerequisites, SigningIn},
        reporting::{RunKind, RunReport},
        source_reader::{PlannedReaders, readers_applying, readers_planning},
        tool_directory_within,
    },
    log::{LevelFilter, trace},
    machine_manifest_document::RepositoriesRoot,
    std::{ffi::OsString, io::Write, process::ExitCode},
};

#[tokio::main]
async fn main() -> ExitCode {
    let arguments =
        Arguments::parsed_from(std::env::args_os()).unwrap_or_else(|refusal| refusal.exit());

    match arguments.debug {
        true => setup_logging(LevelFilter::Info),
        false => setup_logging(LevelFilter::Error),
    }
    trace!("Logging setup successful");

    match run(arguments.task).await {
        Ok(Ending::Concluded(conclusion)) => conclusion.into(),
        Ok(Ending::HandedOver { exit_code }) => std::process::exit(exit_code),
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

enum Ending {
    Concluded(Conclusion),
    HandedOver { exit_code: i32 },
}

async fn run(task: Task) -> Result<Ending> {
    let github = GitHubAccess::new();
    let tool_directory = tool_directory_within(
        &std::env::home_dir().ok_or_else(|| anyhow!("Could not find the home directory"))?,
    );
    match task {
        Task::Plan(arguments) => {
            let report = RunReport::open(&tool_directory, RunKind::Plan)?;
            let machine = LocalMachine::new(&report, &github, tool_directory.clone())?;
            let planned = PlannedRun::resolved(
                ResolvingRun::Plan,
                arguments.labels(),
                arguments.sources,
                &machine,
            )?;
            let prerequisites = prerequisite::assessed(&machine)?;
            print!("{prerequisites}");
            if let Prerequisites::GhAbsent { .. } = prerequisites {
                println!();
                return Ok(Ending::Concluded(Conclusion::of(false)));
            }
            let readers = match readers_planning(&planned.sources, &machine).await? {
                PlannedReaders::Ready(readers) => readers,
                PlannedReaders::SignInFirst(sign_ins) => {
                    for sign_in in sign_ins {
                        println!("  {sign_in}");
                    }
                    println!();
                    return Ok(Ending::Concluded(Conclusion::of(false)));
                }
            };
            let desired_state = load_desired_state(
                &planned.sources,
                planned.labels,
                &repositories_root()?,
                &readers,
            )
            .await?;
            let (change_set, _) = plan(&desired_state, &machine, &report).await?;
            println!("{change_set}");
            Ok(Ending::Concluded(Conclusion::of(
                prerequisites.leave_a_plan_converged(&change_set),
            )))
        }
        Task::Apply(arguments) => {
            let report = RunReport::open(&tool_directory, RunKind::Apply)?;
            let alone = match ApplyLock::taken(&tool_directory) {
                Ok(alone) => alone,
                Err(refusal @ Untaken::AnotherApplyIsRunning) => {
                    report.announce(&refusal.to_string());
                    return Ok(Ending::Concluded(Conclusion::DidNothing));
                }
                Err(Untaken::Unacquirable(unacquirable)) => return Err(unacquirable.into()),
            };
            let operator = match Operator::of_this_run(arguments.yes) {
                Ok(operator) => operator,
                Err(refusal) => {
                    report.announce(&refusal.to_string());
                    return Ok(Ending::Concluded(Conclusion::DidNothing));
                }
            };
            let machine = LocalMachine::new(&report, &github, tool_directory.clone())?;
            let applied = PlannedRun::resolved(
                ResolvingRun::Apply,
                arguments.labels(),
                arguments.run.sources.clone(),
                &machine,
            )?;
            #[cfg(target_family = "windows")]
            machine.note_the_privileges_it_holds();
            let asking = Asking::of_this_process();
            let sign_ins = match prerequisite::installed(&machine).await {
                Ok(prerequisites) => {
                    report.announce(prerequisites.to_string().trim_end());
                    SigningIn::asking(asking)
                }
                Err(unmet) => {
                    report.announce(&format!("Nothing was applied: {unmet}"));
                    return Ok(Ending::Concluded(Conclusion::DidNothing));
                }
            };
            let readers = match readers_applying(&applied.sources, &machine, asking, &mut |line| {
                report.announce(line)
            })
            .await
            {
                Ok(readers) => readers,
                Err(unmet) => {
                    report.announce(&format!("Nothing was applied: {unmet}"));
                    return Ok(Ending::Concluded(Conclusion::DidNothing));
                }
            };
            let desired_state = match load_after_updating_if_it_must(
                arguments.replaced.as_ref(),
                &applied,
                &machine,
                &repositories_root()?,
                &readers,
                &report,
                &operator,
            )
            .await?
            {
                Loaded::Read(desired_state) => desired_state,
                Loaded::DeclinedTheNewerBuild => {
                    return Ok(Ending::Concluded(Conclusion::DidNothing));
                }
                Loaded::ObtainedANewerBuild => {
                    return hand_over_to_the_installed_build(
                        alone,
                        &machine,
                        successor_arguments(
                            std::env::args_os().skip(1),
                            &arguments,
                            CarriedAnswer::Nothing,
                        ),
                    );
                }
            };

            let self_replacement = SelfReplacement::from(arguments.replaced.clone());
            match apply(
                &alone,
                &desired_state,
                &machine,
                &report,
                &operator,
                &sign_ins,
                &self_replacement,
            )
            .await?
            {
                Enactment::Enacted(outcome) => {
                    Ok(Ending::Concluded(Conclusion::of(outcome.is_converged())))
                }
                Enactment::Declined => Ok(Ending::Concluded(Conclusion::DidNothing)),
                Enactment::ReplacedItself(_) => hand_over_to_the_installed_build(
                    alone,
                    &machine,
                    successor_arguments(
                        std::env::args_os().skip(1),
                        &arguments,
                        CarriedAnswer::ChangeSetConfirmed,
                    ),
                ),
            }
        }
        Task::ElevatedBatch(arguments) => {
            let report = RunReport::open(&tool_directory, RunKind::Elevated)?;
            elevation::perform(arguments.batch, &arguments.results, &report).await?;
            Ok(Ending::Concluded(Conclusion::Settled))
        }
    }
}

fn hand_over_to_the_installed_build(
    alone: ApplyLock,
    machine: &LocalMachine<'_, '_>,
    successor_arguments: Vec<OsString>,
) -> Result<Ending> {
    let installed = own_currency().path_within(&machine.binaries_directory());
    drop(alone);
    let status = std::process::Command::new(&installed)
        .args(successor_arguments)
        .status()
        .with_context(|| format!("Could not start {} to carry on", installed.display()))?;

    status
        .code()
        .map(|exit_code| Ending::HandedOver { exit_code })
        .ok_or_else(|| anyhow!("{} ended without an exit status", installed.display()))
}

// ADR 0025
#[cfg(target_family = "windows")]
fn repositories_root() -> Result<RepositoriesRoot> {
    Ok(RepositoriesRoot::try_from(std::path::PathBuf::from(
        "C:\\Repositories",
    ))?)
}

#[cfg(target_family = "unix")]
fn repositories_root() -> Result<RepositoriesRoot> {
    let home = std::env::home_dir().ok_or_else(|| {
        anyhow::anyhow!(
            "Could not find the home directory to resolve the repositories root against"
        )
    })?;
    Ok(RepositoriesRoot::try_from(home.join("Repositories"))?)
}

fn setup_logging(level_filter: LevelFilter) {
    env_logger::builder()
        .filter_level(level_filter)
        .parse_default_env()
        .format(|buffer, record| {
            writeln!(
                buffer,
                "{}:{} {} [{}] - {}",
                record.file().unwrap_or("unknown"),
                record.line().unwrap_or(0),
                chrono::Local::now().format("%H:%M:%S"),
                record.level(),
                record.args()
            )
        })
        .init();
}
