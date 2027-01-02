use {
    super::entries::{Elapsed, Entry, EntryStatus},
    crate::{convergence::ChangeSet, desired_state::ChangeSetResource, machine::Exited},
    std::{
        fmt::{self, Display},
        io::Write,
        path::PathBuf,
        time::Duration,
    },
};

#[derive(Debug, Clone)]
pub enum Reported {
    Said(String),
    Proposed(Box<ChangeSet>),
    Reading(ChangeSetResource),
    Converged(ChangeSetResource),
    Exited {
        speaking_for: Option<Entry>,
        program: PathBuf,
        exited: Exited,
    },
    Silent {
        label: String,
        silence: Silence,
        log_path: PathBuf,
    },
    Became(EntryChange),
    Diagnosed(Vec<Diagnosis>),
    Remarked(Remark),
    Tallied(Tally),
}

impl Display for Reported {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reported::Said(text) => formatter.write_str(text),
            Reported::Proposed(change_set) => Display::fmt(change_set, formatter),
            Reported::Reading(resource) => write!(formatter, "reading {resource}"),
            Reported::Converged(resource) => write!(formatter, "converged {resource}"),
            Reported::Exited {
                speaking_for,
                program,
                exited,
            } => {
                if let Some(entry) = speaking_for {
                    write!(formatter, "{entry}: ")?;
                }
                write!(formatter, "{} {exited}", program.display())
            }
            Reported::Silent {
                label,
                silence,
                log_path,
            } => write!(
                formatter,
                "{label} has said nothing for {} minutes. Still waiting; its output is going to {}",
                silence.whole_minutes(),
                log_path.display()
            ),
            Reported::Became(change) => Display::fmt(change, formatter),
            Reported::Diagnosed(diagnoses) => {
                formatter.write_str("diagnostics")?;
                diagnoses
                    .iter()
                    .try_for_each(|diagnosis| write!(formatter, "\n{diagnosis}"))
            }
            Reported::Remarked(remark) => Display::fmt(remark, formatter),
            Reported::Tallied(tally) => Display::fmt(tally, formatter),
        }
    }
}

pub trait Audience: Send {
    fn shown(&mut self, reported: &Reported);
    fn logged(&mut self, reported: &Reported);
}

impl<Output: Write + Send> Audience for Output {
    fn shown(&mut self, reported: &Reported) {
        let _ = writeln!(self, "{reported}");
    }

    fn logged(&mut self, _: &Reported) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct Silence(Duration);

impl From<Duration> for Silence {
    fn from(duration: Duration) -> Self {
        Self(duration)
    }
}

impl Silence {
    pub fn whole_minutes(self) -> u64 {
        self.0.as_secs() / 60
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryChange {
    pub entry: Entry,
    pub status: EntryStatus,
}

impl Display for EntryChange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: {}",
            self.entry,
            self.status.as_a_line(self.entry.verb())
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    pub change: EntryChange,
    pub output: Vec<String>,
    pub reason: String,
}

impl Display for Diagnosis {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.change, formatter)?;
        self.output
            .iter()
            .map(String::as_str)
            .chain(self.reason.lines())
            .try_for_each(|line| write!(formatter, "\n  {line}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remark {
    Uncloned(String),
    Unfetched(String),
    Undecided(String),
    Migrated(String),
    Noticed(String),
}

impl Display for Remark {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Remark::Uncloned(workspace) => write!(
                formatter,
                "uncloned {workspace} (its members are unknown until it is cloned)"
            ),
            Remark::Unfetched(unfetched) => write!(formatter, "unfetched {unfetched}"),
            Remark::Undecided(undecided) => write!(formatter, "undecided {undecided}"),
            Remark::Migrated(migration) => write!(formatter, "migrated {migration}"),
            Remark::Noticed(notice) => write!(formatter, "notice {notice}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    pub converged: usize,
    pub failed: usize,
    pub held: usize,
    pub left_standing: Option<StandingTally>,
    pub removed: usize,
    pub migrated: usize,
    pub passes: usize,
    pub took: Duration,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StandingTally {
    pub blocked: usize,
    pub uncloned: usize,
    pub unfetched: usize,
    pub undecided: usize,
    pub did_not_take: usize,
}

impl Display for Tally {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} converged, {} failed, {} held, ",
            self.converged, self.failed, self.held,
        )?;
        if let Some(standing) = &self.left_standing {
            write!(
                formatter,
                "{} still blocked, {} still uncloned, {} unfetched, {} undecided, \
                 {} did not take, ",
                standing.blocked,
                standing.uncloned,
                standing.unfetched,
                standing.undecided,
                standing.did_not_take,
            )?;
        }
        write!(
            formatter,
            "{} removed, {} migrated, over {} pass(es) in {}",
            self.removed,
            self.migrated,
            self.passes,
            Elapsed::from(self.took)
        )
    }
}
