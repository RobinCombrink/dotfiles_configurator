use {
    super::reported::{Audience, Diagnosis, EntryChange, Remark, Reported, StandingTally, Tally},
    crate::{
        convergence::{HeldReason, Lane},
        machine::PrivilegeRefusal,
    },
    clock::Clock,
    configuration::{Resource, ResourceKind},
    indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressState, ProgressStyle},
    std::{
        fmt::{self, Display},
        io,
        sync::{Arc, Mutex, PoisonError},
        time::{Duration, Instant},
    },
};

const SPINNER_TICK: Duration = Duration::from_millis(120);

const LANE_COLUMN: usize = 12;
const KIND_COLUMN: usize = 20;
const NAME_COLUMN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    lane: Lane,
    subject: Subject,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Subject {
    Resource(ResourceKind),
    WorkspaceBuild { workspace: String },
    WingetSources,
    Removal,
}

impl Display for Subject {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Subject::Resource(kind) => Display::fmt(kind, formatter),
            Subject::WorkspaceBuild { .. } => formatter.write_str("workspace build"),
            Subject::WingetSources => formatter.write_str("source update"),
            Subject::Removal => formatter.write_str("removal"),
        }
    }
}

impl Entry {
    pub fn new(lane: Lane, resource: &Resource) -> Self {
        Self::resource(lane, resource.kind(), resource.name())
    }

    pub fn resource(lane: Lane, kind: ResourceKind, name: String) -> Self {
        Self {
            lane,
            subject: Subject::Resource(kind),
            name,
        }
    }

    pub fn workspace_build(workspace: impl Display) -> Self {
        Self {
            lane: Lane::Cargo,
            subject: Subject::WorkspaceBuild {
                workspace: workspace.to_string(),
            },
            name: "build".to_owned(),
        }
    }

    pub fn winget_sources() -> Self {
        Self {
            lane: Lane::Install,
            subject: Subject::WingetSources,
            name: "winget sources".to_owned(),
        }
    }

    pub fn removal(lane: Lane, removed: impl Display) -> Self {
        Self {
            lane,
            subject: Subject::Removal,
            name: removed.to_string(),
        }
    }

    fn on_the_table(&self) -> String {
        format!(
            "{:<LANE_COLUMN$} {:<KIND_COLUMN$} {:<NAME_COLUMN$}",
            self.lane.to_string(),
            self.subject.to_string(),
            self.name
        )
    }

    pub(super) fn verb(&self) -> Verb {
        Verb::of(&self.subject)
    }
}

impl Display for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "[{}] {}", self.lane, self.name)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Verb {
    present: &'static str,
    past: &'static str,
}

impl Verb {
    fn of(subject: &Subject) -> Self {
        let (present, past) = match subject {
            Subject::Resource(ResourceKind::Repository) => ("cloning", "cloned"),
            Subject::Resource(ResourceKind::Application | ResourceKind::Package) => {
                ("installing", "installed")
            }
            Subject::Resource(ResourceKind::EnvironmentVariable) => ("setting", "set"),
            Subject::Resource(ResourceKind::Symlink | ResourceKind::DirectoryLinks) => {
                ("linking", "linked")
            }
            Subject::Resource(ResourceKind::Registration) => ("registering", "registered"),
            Subject::Resource(ResourceKind::Command) => ("running", "ran"),
            Subject::WorkspaceBuild { .. } => ("building", "built"),
            Subject::WingetSources => ("updating", "updated"),
            Subject::Removal => ("removing", "removed"),
        };
        Self { present, past }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryStatus {
    Running {
        elapsed: Duration,
        advance: Option<Advance>,
    },
    Converged {
        took: Duration,
    },
    WaitingForElevation,
    WaitingForItsLane,
    Failed,
    Held,
    Blocked,
    DidNotTake,
}

impl EntryStatus {
    pub(super) fn as_a_line(self, verb: Verb) -> String {
        match self {
            EntryStatus::Running { .. } => verb.present.to_owned(),
            EntryStatus::Converged { took } => format!("{} {}", verb.past, Elapsed::from(took)),
            EntryStatus::WaitingForElevation => "waiting for elevation".to_owned(),
            EntryStatus::WaitingForItsLane => "waiting for its lane".to_owned(),
            EntryStatus::Failed => "failed".to_owned(),
            EntryStatus::Held => "held".to_owned(),
            EntryStatus::Blocked => "blocked".to_owned(),
            EntryStatus::DidNotTake => "did not take".to_owned(),
        }
    }

    fn on_the_table(self, verb: Verb) -> String {
        match self {
            EntryStatus::Running {
                advance:
                    Some(Advance {
                        verb,
                        percent: Some(percent),
                    }),
                ..
            } => format!("{verb} {percent}%"),
            EntryStatus::Running {
                elapsed,
                advance:
                    Some(Advance {
                        verb,
                        percent: None,
                    }),
            } => format!("{verb}… {}", Elapsed::from(elapsed)),
            EntryStatus::Running {
                elapsed,
                advance: None,
            } => format!("{}… {}", verb.present, Elapsed::from(elapsed)),
            not_running @ (EntryStatus::Converged { .. }
            | EntryStatus::WaitingForElevation
            | EntryStatus::WaitingForItsLane
            | EntryStatus::Failed
            | EntryStatus::Held
            | EntryStatus::Blocked
            | EntryStatus::DidNotTake) => not_running.as_a_line(verb),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryOutcome {
    Converged,
    Failed { reason: String },
    Refused { refusal: PrivilegeRefusal },
    Held { reason: HeldReason },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ending {
    Converged,
    Failed(String),
    Held(String),
    Blocked(String),
    DidNotTake(String),
}

impl From<EntryOutcome> for Ending {
    fn from(outcome: EntryOutcome) -> Self {
        match outcome {
            EntryOutcome::Converged => Ending::Converged,
            EntryOutcome::Failed { reason } => Ending::Failed(reason),
            EntryOutcome::Refused { refusal } => Ending::Failed(refusal.to_string()),
            EntryOutcome::Held { reason } => Ending::Held(reason.to_string()),
        }
    }
}

impl Ending {
    fn is_converged(&self) -> bool {
        match self {
            Ending::Converged => true,
            Ending::Failed(_) | Ending::Held(_) | Ending::Blocked(_) | Ending::DidNotTake(_) => {
                false
            }
        }
    }

    fn reason(&self) -> Option<&str> {
        match self {
            Ending::Converged => None,
            Ending::Failed(reason)
            | Ending::Held(reason)
            | Ending::Blocked(reason)
            | Ending::DidNotTake(reason) => Some(reason),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Closing {
    pub converged: usize,
    pub failed: usize,
    pub held: usize,
    pub removed: usize,
    pub migrated: Vec<String>,
    pub notices: Vec<String>,
    pub passes: usize,
    pub left_standing: Option<StillStanding>,
}

impl Closing {
    fn tally(&self, took: Duration) -> Tally {
        Tally {
            converged: self.converged,
            failed: self.failed,
            held: self.held,
            left_standing: self.left_standing.as_ref().map(StillStanding::tally),
            removed: self.removed,
            migrated: self.migrated.len(),
            passes: self.passes,
            took,
        }
    }

    fn remarks(self) -> Vec<Remark> {
        let standing = self.left_standing.unwrap_or_default();
        standing
            .uncloned
            .into_iter()
            .map(Remark::Uncloned)
            .chain(standing.unfetched.into_iter().map(Remark::Unfetched))
            .chain(standing.undecided.into_iter().map(Remark::Undecided))
            .chain(self.migrated.into_iter().map(Remark::Migrated))
            .chain(self.notices.into_iter().map(Remark::Noticed))
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StillStanding {
    pub blocked: Vec<(Entry, String)>,
    pub uncloned: Vec<String>,
    pub unfetched: Vec<String>,
    pub undecided: Vec<String>,
    pub did_not_take: Vec<(Entry, String)>,
}

impl StillStanding {
    fn tally(&self) -> StandingTally {
        StandingTally {
            blocked: self.blocked.len(),
            uncloned: self.uncloned.len(),
            unfetched: self.unfetched.len(),
            undecided: self.undecided.len(),
            did_not_take: self.did_not_take.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Elapsed {
    Seconds(u64),
    Minutes {
        minutes: u64,
        seconds: u64,
    },
    Hours {
        hours: u64,
        minutes: u64,
        seconds: u64,
    },
}

impl From<Duration> for Elapsed {
    fn from(duration: Duration) -> Self {
        let seconds = duration.as_secs();
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        match (hours, minutes) {
            (0, 0) => Elapsed::Seconds(seconds),
            (0, _) => Elapsed::Minutes { minutes, seconds },
            _ => Elapsed::Hours {
                hours,
                minutes,
                seconds,
            },
        }
    }
}

impl Display for Elapsed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Elapsed::Seconds(seconds) => write!(formatter, "{seconds}s"),
            Elapsed::Minutes { minutes, seconds } => write!(formatter, "{minutes}m{seconds}s"),
            Elapsed::Hours {
                hours,
                minutes,
                seconds,
            } => write!(formatter, "{hours}h{minutes}m{seconds}s"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Advance {
    verb: &'static str,
    percent: Option<u64>,
}

impl Advance {
    pub fn of(verb: &'static str, position: u64, length: Option<u64>) -> Self {
        let percent = length
            .filter(|length| *length > 0)
            .map(|length| position.min(length) * 100 / length);
        Self { verb, percent }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Working(Option<Advance>),
    WaitingForElevation,
    WaitingForItsLane,
}

impl Phase {
    fn status(self, began: Instant, now: Instant) -> EntryStatus {
        match self {
            Phase::Working(advance) => EntryStatus::Running {
                elapsed: now.saturating_duration_since(began),
                advance,
            },
            Phase::WaitingForElevation => EntryStatus::WaitingForElevation,
            Phase::WaitingForItsLane => EntryStatus::WaitingForItsLane,
        }
    }
}

#[derive(Clone)]
struct SharedPhase(Arc<Mutex<Phase>>);

impl SharedPhase {
    fn working() -> Self {
        Self(Arc::new(Mutex::new(Phase::Working(None))))
    }

    fn read(&self) -> Phase {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn enter(&self, phase: Phase) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = phase;
    }
}

struct Row {
    entry: Entry,
    began: Instant,
    output: Vec<String>,
    phase: SharedPhase,
    ending: Option<(Ending, Instant)>,
}

impl Row {
    fn status(&self, now: Instant) -> EntryStatus {
        match &self.ending {
            None => self.phase.read().status(self.began, now),
            Some((Ending::Converged, ended)) => EntryStatus::Converged {
                took: ended.saturating_duration_since(self.began),
            },
            Some((Ending::Failed(_), _)) => EntryStatus::Failed,
            Some((Ending::Held(_), _)) => EntryStatus::Held,
            Some((Ending::Blocked(_), _)) => EntryStatus::Blocked,
            Some((Ending::DidNotTake(_), _)) => EntryStatus::DidNotTake,
        }
    }

    fn change(&self, now: Instant) -> EntryChange {
        EntryChange {
            entry: self.entry.clone(),
            status: self.status(now),
        }
    }

    fn diagnosis(&self, now: Instant) -> Option<Diagnosis> {
        let (ending, _) = self.ending.as_ref()?;
        Some(Diagnosis {
            change: self.change(now),
            output: self.output.clone(),
            reason: ending.reason()?.to_owned(),
        })
    }
}

struct Board {
    began: Instant,
    rows: Vec<Row>,
}

impl Board {
    fn running(&self, entry: &Entry) -> Option<usize> {
        self.rows
            .iter()
            .rposition(|row| row.entry == *entry && row.ending.is_none())
    }

    fn started(&mut self, entry: &Entry, at: Instant) -> &Row {
        self.rows.push(Row {
            entry: entry.clone(),
            began: at,
            output: Vec::new(),
            phase: SharedPhase::working(),
            ending: None,
        });
        &self.rows[self.rows.len() - 1]
    }

    fn spoke(&mut self, entry: &Entry, line: &str) {
        if let Some(position) = self.running(entry) {
            self.rows[position].output.push(line.to_owned());
        }
    }

    fn became(&self, entry: &Entry, phase: Phase) {
        if let Some(position) = self.running(entry) {
            self.rows[position].phase.enter(phase);
        }
    }

    fn ended(&mut self, entry: &Entry, ending: Ending, at: Instant) -> &Row {
        let position = match self.running(entry) {
            Some(position) => position,
            None => {
                self.started(entry, at);
                self.rows.len() - 1
            }
        };
        let row = &mut self.rows[position];
        if ending == Ending::Converged {
            row.output = Vec::new();
        }
        row.ending = Some((ending, at));
        row
    }

    fn did_not_take(&mut self, entry: &Entry, reason: String, at: Instant) -> &Row {
        let converged = self.rows.iter().rposition(|row| {
            row.entry == *entry
                && row
                    .ending
                    .as_ref()
                    .is_some_and(|(ending, _)| ending.is_converged())
        });
        let Some(position) = converged else {
            return self.ended(entry, Ending::DidNotTake(reason), at);
        };

        let row = &mut self.rows[position];
        let ended = row.ending.as_ref().map_or(at, |(_, ended)| *ended);
        row.ending = Some((Ending::DidNotTake(reason), ended));
        row
    }

    fn diagnoses(&self, now: Instant) -> Vec<Diagnosis> {
        self.rows
            .iter()
            .filter_map(|row| row.diagnosis(now))
            .collect()
    }
}

// 2026-08-07: indicatif draws nothing at all where standard error is not a terminal.
// ADR 0013
pub enum Screen {
    Terminal,
    Lines(Box<dyn Audience>),
}

impl fmt::Debug for Screen {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Screen::Terminal => formatter.write_str("Terminal"),
            Screen::Lines(_) => formatter.write_str("Lines"),
        }
    }
}

impl Screen {
    pub fn of_this_process() -> Self {
        match io::IsTerminal::is_terminal(&io::stderr()) {
            true => Screen::Terminal,
            false => Screen::Lines(Box::new(io::stderr())),
        }
    }

    pub(super) fn draw_target(&self) -> ProgressDrawTarget {
        match self {
            Screen::Terminal => ProgressDrawTarget::stderr(),
            Screen::Lines(_) => ProgressDrawTarget::hidden(),
        }
    }
}

pub(super) struct Presentation<C: Clock> {
    screen: Screen,
    clock: C,
    progress: MultiProgress,
    board: Board,
    table: Vec<(Entry, ProgressBar)>,
    concluded: bool,
}

impl<C: Clock> Presentation<C> {
    pub(super) fn new(screen: Screen, progress: MultiProgress, began: Instant, clock: C) -> Self {
        Self {
            screen,
            clock,
            progress,
            board: Board {
                began,
                rows: Vec::new(),
            },
            table: Vec::new(),
            concluded: false,
        }
    }

    pub(super) fn show(&mut self, reported: &Reported) {
        match &mut self.screen {
            Screen::Lines(audience) => audience.shown(reported),
            Screen::Terminal if self.concluded => eprintln!("{reported}"),
            Screen::Terminal => {
                let _ = self.progress.println(reported.to_string());
            }
        }
    }

    pub(super) fn logged(&mut self, reported: &Reported) {
        match &mut self.screen {
            Screen::Lines(audience) => audience.logged(reported),
            Screen::Terminal => {}
        }
    }

    pub(super) fn table_is_live(&self) -> bool {
        match self.screen {
            Screen::Terminal => !self.table.is_empty() && !self.concluded,
            Screen::Lines(_) => false,
        }
    }

    pub(super) fn started(&mut self, entry: &Entry, at: Instant) -> EntryChange {
        let row = self.board.started(entry, at);
        let change = row.change(at);
        let phase = row.phase.clone();
        match &mut self.screen {
            Screen::Lines(audience) => audience.shown(&Reported::Became(change.clone())),
            Screen::Terminal => {
                let row = self
                    .progress
                    .add(running_row(entry, at, phase, self.clock.clone()));
                self.table.push((entry.clone(), row));
            }
        }
        change
    }

    pub(super) fn spoke(&mut self, entry: &Entry, line: &str) {
        self.board.spoke(entry, line);
        let Some(text) = newest_text(line) else {
            return;
        };
        if let Some(row) = self.running_on_the_table(entry) {
            row.set_message(text);
        }
    }

    pub(super) fn advanced(&mut self, entry: &Entry, advance: Option<Advance>) {
        self.board.became(entry, Phase::Working(advance));
    }

    pub(super) fn awaiting_elevation(&mut self, entry: &Entry) {
        self.became(entry, Phase::WaitingForElevation);
    }

    pub(super) fn awaiting_its_lane(&mut self, entry: &Entry) {
        self.became(entry, Phase::WaitingForItsLane);
    }

    pub(super) fn resumed(&mut self, entry: &Entry) {
        self.became(entry, Phase::Working(None));
    }

    fn became(&mut self, entry: &Entry, phase: Phase) {
        self.board.became(entry, phase);
        if let Some(row) = self.running_on_the_table(entry) {
            row.set_message("");
        }
    }

    fn running_on_the_table(&self, entry: &Entry) -> Option<&ProgressBar> {
        self.table
            .iter()
            .rfind(|(drawn, row)| drawn == entry && !row.is_finished())
            .map(|(_, row)| row)
    }

    pub(super) fn finished(
        &mut self,
        entry: &Entry,
        outcome: EntryOutcome,
        at: Instant,
    ) -> EntryChange {
        self.ended(entry, Ending::from(outcome), at)
    }

    fn ended(&mut self, entry: &Entry, ending: Ending, at: Instant) -> EntryChange {
        let change = self.board.ended(entry, ending, at).change(at);
        self.redrawn(&change);
        change
    }

    fn did_not_take(&mut self, entry: &Entry, reason: String, at: Instant) -> EntryChange {
        let change = self.board.did_not_take(entry, reason, at).change(at);
        self.redrawn(&change);
        change
    }

    fn redrawn(&mut self, change: &EntryChange) {
        let EntryChange { entry, status } = change;
        match &mut self.screen {
            Screen::Lines(audience) => audience.shown(&Reported::Became(change.clone())),
            Screen::Terminal => {
                let drawn = self.running_on_the_table(entry).cloned().or_else(|| {
                    self.table
                        .iter()
                        .rfind(|(drawn, _)| drawn == entry)
                        .map(|(_, row)| row.clone())
                });
                let row = match drawn {
                    Some(row) => row,
                    None => {
                        let row = self.progress.add(ProgressBar::new_spinner());
                        self.table.push((entry.clone(), row.clone()));
                        row
                    }
                };
                row.set_style(finished_row_style());
                row.set_prefix(entry.on_the_table());
                row.finish_with_message(status.on_the_table(entry.verb()));
            }
        }
    }

    pub(super) fn concluded(&mut self, closing: Closing, at: Instant) -> Vec<Reported> {
        if self.concluded {
            return Vec::new();
        }

        let mut written_down = Vec::new();
        let standing = closing.left_standing.clone().unwrap_or_default();
        for (entry, reason) in standing.blocked {
            let change = self.ended(&entry, Ending::Blocked(reason), at);
            written_down.push(Reported::Became(change));
        }
        for (entry, reason) in standing.did_not_take {
            let change = self.did_not_take(&entry, reason, at);
            written_down.push(Reported::Became(change));
        }

        let took = at.saturating_duration_since(self.board.began);
        let tally = Reported::Tallied(closing.tally(took));
        let remarks: Vec<Reported> = closing
            .remarks()
            .into_iter()
            .map(Reported::Remarked)
            .collect();
        written_down.extend(remarks.iter().cloned());
        written_down.push(tally.clone());

        let diagnoses = self.board.diagnoses(at);
        let diagnosed = (!diagnoses.is_empty()).then_some(Reported::Diagnosed(diagnoses));
        let shown: Vec<Reported> = match &self.screen {
            Screen::Lines(_) => diagnosed
                .into_iter()
                .chain(remarks)
                .chain([tally])
                .collect(),
            Screen::Terminal => [tally]
                .into_iter()
                .chain(remarks)
                .chain(diagnosed)
                .collect(),
        };

        if let Screen::Terminal = self.screen {
            self.progress.set_draw_target(ProgressDrawTarget::hidden());
        }
        self.concluded = true;
        for reported in &shown {
            self.show(reported);
        }
        written_down
    }
}

fn newest_text(line: &str) -> Option<String> {
    console::strip_ansi_codes(line)
        .split('\r')
        .map(|part| {
            part.chars()
                .map(|character| match character {
                    '\t' => ' ',
                    other => other,
                })
                .filter(|character| !character.is_control())
                .collect::<String>()
        })
        .rfind(|text| !text.is_empty())
}

fn running_row(
    entry: &Entry,
    began: Instant,
    phase: SharedPhase,
    clock: impl Clock,
) -> ProgressBar {
    let verb = entry.verb();
    let style = ProgressStyle::with_template("{spinner:.green} {prefix} {status}  {wide_msg}")
        .unwrap_or_else(|_| ProgressStyle::default_spinner())
        .with_key(
            "status",
            move |_: &ProgressState, written: &mut dyn fmt::Write| {
                let status = phase.read().status(began, clock.instant());
                let _ = written.write_str(&status.on_the_table(verb));
            },
        );

    let row = ProgressBar::new_spinner()
        .with_style(style)
        .with_prefix(entry.on_the_table());
    row.enable_steady_tick(SPINNER_TICK);
    row
}

fn finished_row_style() -> ProgressStyle {
    ProgressStyle::with_template("  {prefix} {msg}")
        .unwrap_or_else(|_| ProgressStyle::default_bar())
}

#[cfg(test)]
pub(super) mod tests;
