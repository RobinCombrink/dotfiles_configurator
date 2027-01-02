use {
    crate::{
        configuration_source::{AbsoluteDirectory, ConfigurationSource, NotASource},
        currency::{SelfReplacement, this_build},
        handover::Handover,
        machine::{ElevatedBatch, local::elevation},
    },
    clap::{Args, Parser, Subcommand},
    configuration::{Host, Labels, MachineClass, NotAVersion, Version},
    std::{ffi::OsString, fmt::Display, path::PathBuf},
    strum::VariantArray,
};

#[derive(Debug, thiserror::Error)]
enum UnresolvedSource {
    #[error("{value:?} cannot be resolved: {failure}")]
    NoWorkingDirectory {
        value: String,
        failure: std::io::Error,
    },
    #[error("{0:?} cannot be resolved against a working directory that is not absolute")]
    WorkingDirectoryNotAbsolute(String),
    #[error(transparent)]
    NotASource(#[from] NotASource),
}

fn source_named_in_the_working_directory(
    value: &str,
) -> Result<ConfigurationSource, UnresolvedSource> {
    let working_directory =
        std::env::current_dir().map_err(|failure| UnresolvedSource::NoWorkingDirectory {
            value: value.to_owned(),
            failure,
        })?;
    let working_directory = AbsoluteDirectory::of(working_directory)
        .ok_or_else(|| UnresolvedSource::WorkingDirectoryNotAbsolute(value.to_owned()))?;
    Ok(ConfigurationSource::named(value, &working_directory)?)
}

fn every_spelling_of<Label: VariantArray + Display>() -> String {
    Label::VARIANTS
        .iter()
        .map(|label| format!("`{label}`"))
        .collect::<Vec<_>>()
        .join(" or ")
}

#[derive(Args)]
struct LabelFlags {
    #[arg(
        short = 'm',
        long = "machine",
        value_name = "MACHINE",
        required = false,
        requires = "host",
        help = format!(
            "Which class of machine this is — {}. Named together with --host or not at all; \
             named nowhere, the labels the machine manifest records are used. A configuration \
             applies when its selector names this class or no class at all.",
            every_spelling_of::<MachineClass>()
        )
    )]
    machine: MachineClass,
    #[arg(
        long = "host",
        value_name = "HOST",
        required = false,
        requires = "machine",
        help = format!(
            "Where this machine runs — {}. Named together with --machine or not at all; named \
             nowhere, the labels the machine manifest records are used. A configuration applies \
             when its selector names this host or no host at all.",
            every_spelling_of::<Host>()
        )
    )]
    host: Host,
}

impl From<LabelFlags> for Labels {
    fn from(flags: LabelFlags) -> Self {
        Labels {
            class: flags.machine,
            host: flags.host,
        }
    }
}

#[derive(Args)]
struct RunFlags {
    #[command(flatten)]
    labels: Option<LabelFlags>,
    #[arg(
        short = 's',
        long = "source",
        value_name = "SOURCE",
        value_parser = source_named_in_the_working_directory,
        help = "Where to read configurations from, as `local:<directory>` or \
                `github:<owner>/<repo>/<directory>`. Repeatable; read in the order given. Named \
                nowhere, the sources the last apply recorded are read, or the default source \
                where a machine is named."
    )]
    sources: Vec<ConfigurationSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArguments {
    pub labels: Option<Labels>,
    pub sources: Vec<ConfigurationSource>,
}

impl From<RunFlags> for RunArguments {
    fn from(flags: RunFlags) -> Self {
        RunArguments {
            labels: flags.labels.map(Labels::from),
            sources: flags.sources,
        }
    }
}

#[derive(Args)]
struct ApplyFlags {
    #[command(flatten)]
    run: RunFlags,
    #[arg(
        long = "yes",
        num_args = 0,
        help = "Enact the change set without being asked to confirm it. The change set is \
                printed either way, and a run with no terminal to ask at needs this."
    )]
    yes: bool,
    #[arg(
        long = "replaced",
        hide = true,
        value_name = "VERSION",
        value_parser = version_named,
        help = "The build this one replaced earlier in the same run, which it carries on from."
    )]
    replaced: Option<Version>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyArguments {
    pub run: RunArguments,
    pub yes: bool,
    pub self_replacement: SelfReplacement,
}

impl From<ApplyFlags> for ApplyArguments {
    fn from(flags: ApplyFlags) -> Self {
        ApplyArguments {
            run: RunArguments::from(flags.run),
            yes: flags.yes,
            self_replacement: SelfReplacement::from(flags.replaced),
        }
    }
}

fn version_named(spelled: &str) -> Result<Version, NotAVersion> {
    Version::try_from(spelled)
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ElevatedBatchArguments {
    #[arg(
        long = elevation::BATCH,
        value_parser = batch_named,
        help = "The entries to settle, as the apply that asked for elevation wrote them."
    )]
    pub batch: ElevatedBatch<()>,
    #[arg(
        long = elevation::RESULTS,
        help = "Where to write what each entry settled to, for the apply that asked to read."
    )]
    pub results: PathBuf,
}

fn batch_named(written: &str) -> Result<ElevatedBatch<()>, String> {
    serde_json::from_str(written).map_err(|fault| format!("not an elevated batch: {fault}"))
}

#[derive(Subcommand)]
enum TaskFlags {
    #[command(
        about = "Report the change set that would close every drift, without touching the machine"
    )]
    Plan(RunFlags),
    #[command(about = "Show the change set, ask once, then enact it until a pass changes nothing")]
    Apply(ApplyFlags),
    #[command(
        name = elevation::ELEVATED_BATCH,
        hide = true,
        about = "Settle the entries an apply was refused for want of elevation, elevated"
    )]
    ElevatedBatch(ElevatedBatchArguments),
}

#[derive(Debug)]
pub enum Task {
    Plan(RunArguments),
    Apply(ApplyArguments),
    ElevatedBatch(ElevatedBatchArguments),
}

impl From<TaskFlags> for Task {
    fn from(flags: TaskFlags) -> Self {
        match flags {
            TaskFlags::Plan(run) => Task::Plan(run.into()),
            TaskFlags::Apply(apply) => Task::Apply(apply.into()),
            TaskFlags::ElevatedBatch(batch) => Task::ElevatedBatch(batch),
        }
    }
}

#[derive(Parser)]
#[command(
    version,
    about = "Bring this machine into the state its configurations declare, changing only what \
             has drifted",
    long_about = None
)]
struct Flags {
    #[command(subcommand)]
    task: TaskFlags,
}

#[derive(Debug)]
pub struct Arguments {
    pub task: Task,
}

impl Arguments {
    pub fn parsed_from(
        arguments: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    ) -> Result<Self, clap::Error> {
        let flags = Flags::try_parse_from(arguments)?;
        Ok(Self {
            task: flags.task.into(),
        })
    }
}

pub fn successor_arguments(
    own_arguments: impl IntoIterator<Item = OsString>,
    arguments: &ApplyArguments,
    handover: &Handover,
) -> Vec<OsString> {
    let mut successor: Vec<OsString> = own_arguments.into_iter().collect();
    successor.push(OsString::from("--replaced"));
    successor.push(OsString::from(this_build().to_string()));
    if handover.confirms_the_change_set() && !arguments.yes {
        successor.push(OsString::from("--yes"));
    }
    successor
}

#[cfg(test)]
mod tests;
