use {
    crate::{
        convergence::{HeldReason, Lane},
        machine::PrivilegeRefusal,
    },
    clock::Clock,
    configuration::{Resource, ResourceKind},
    indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressState, ProgressStyle},
    std::{
        fmt::{self, Display},
        io::{self, Write},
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

    fn verb(&self) -> Verb {
        Verb::of(&self.subject)
    }
}

impl Display for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "[{}] {}", self.lane, self.name)
    }
}

#[derive(Debug, Clone, Copy)]
struct Verb {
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
    fn as_a_line(self, verb: Verb) -> String {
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StillStanding {
    pub blocked: Vec<(Entry, String)>,
    pub uncloned: Vec<String>,
    pub unfetched: Vec<String>,
    pub undecided: Vec<String>,
    pub did_not_take: Vec<(Entry, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Elapsed {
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

    fn state_line(&self, now: Instant) -> String {
        format!(
            "{}: {}",
            self.entry,
            self.status(now).as_a_line(self.entry.verb())
        )
    }

    fn reason(&self) -> Option<&str> {
        self.ending.as_ref().and_then(|(ending, _)| ending.reason())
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

    fn diagnostics(&self, now: Instant) -> Option<String> {
        let diagnosed: Vec<&Row> = self
            .rows
            .iter()
            .filter(|row| row.reason().is_some())
            .collect();
        if diagnosed.is_empty() {
            return None;
        }

        let mut written = String::from("diagnostics");
        for row in diagnosed {
            written.push('\n');
            written.push_str(&row.state_line(now));
            let reason = row.reason().unwrap_or_default();
            for line in row.output.iter().map(String::as_str).chain(reason.lines()) {
                written.push_str("\n  ");
                written.push_str(line);
            }
        }
        Some(written)
    }
}

struct Tally<'closing> {
    closing: &'closing Closing,
    duration: Duration,
}

impl Display for Tally<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} converged, {} failed, {} held, ",
            self.closing.converged, self.closing.failed, self.closing.held,
        )?;
        if let Some(standing) = &self.closing.left_standing {
            write!(
                formatter,
                "{} still blocked, {} still uncloned, {} unfetched, {} undecided, \
                 {} did not take, ",
                standing.blocked.len(),
                standing.uncloned.len(),
                standing.unfetched.len(),
                standing.undecided.len(),
                standing.did_not_take.len(),
            )?;
        }
        write!(
            formatter,
            "{} removed, {} migrated, over {} pass(es) in {}",
            self.closing.removed,
            self.closing.migrated.len(),
            self.closing.passes,
            Elapsed::from(self.duration)
        )
    }
}

// 2026-08-07: indicatif draws nothing at all where standard error is not a terminal.
// ADR 0013
pub enum Screen {
    Terminal,
    Lines(Box<dyn Write + Send>),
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

    pub(super) fn show(&mut self, message: &str) {
        match &mut self.screen {
            Screen::Lines(output) => {
                let _ = writeln!(output, "{message}");
            }
            Screen::Terminal if self.concluded => eprintln!("{message}"),
            Screen::Terminal => {
                let _ = self.progress.println(message);
            }
        }
    }

    pub(super) fn table_is_live(&self) -> bool {
        match self.screen {
            Screen::Terminal => !self.table.is_empty() && !self.concluded,
            Screen::Lines(_) => false,
        }
    }

    pub(super) fn started(&mut self, entry: &Entry, at: Instant) -> String {
        let row = self.board.started(entry, at);
        let state_line = row.state_line(at);
        let phase = row.phase.clone();
        match &mut self.screen {
            Screen::Lines(output) => {
                let _ = writeln!(output, "{state_line}");
            }
            Screen::Terminal => {
                let row = self
                    .progress
                    .add(running_row(entry, at, phase, self.clock.clone()));
                self.table.push((entry.clone(), row));
            }
        }
        state_line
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

    pub(super) fn finished(&mut self, entry: &Entry, outcome: EntryOutcome, at: Instant) -> String {
        self.ended(entry, Ending::from(outcome), at)
    }

    fn ended(&mut self, entry: &Entry, ending: Ending, at: Instant) -> String {
        let row = self.board.ended(entry, ending, at);
        let state_line = row.state_line(at);
        let on_the_table = row.status(at).on_the_table(entry.verb());
        self.redrawn(entry, &state_line, on_the_table);
        state_line
    }

    fn did_not_take(&mut self, entry: &Entry, reason: String, at: Instant) -> String {
        let row = self.board.did_not_take(entry, reason, at);
        let state_line = row.state_line(at);
        let on_the_table = row.status(at).on_the_table(entry.verb());
        self.redrawn(entry, &state_line, on_the_table);
        state_line
    }

    fn redrawn(&mut self, entry: &Entry, state_line: &str, on_the_table: String) {
        match &mut self.screen {
            Screen::Lines(output) => {
                let _ = writeln!(output, "{state_line}");
            }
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
                row.finish_with_message(on_the_table);
            }
        }
    }

    pub(super) fn concluded(&mut self, closing: Closing, at: Instant) -> Vec<String> {
        if self.concluded {
            return Vec::new();
        }

        let mut written_down = Vec::new();
        let standing = closing.left_standing.clone().unwrap_or_default();
        for (entry, reason) in &standing.blocked {
            written_down.push(self.ended(entry, Ending::Blocked(reason.clone()), at));
        }
        for (entry, reason) in &standing.did_not_take {
            written_down.push(self.did_not_take(entry, reason.clone(), at));
        }

        let tally = Tally {
            closing: &closing,
            duration: at.saturating_duration_since(self.board.began),
        }
        .to_string();
        let mut afterwards: Vec<String> = standing
            .uncloned
            .iter()
            .map(|workspace| {
                format!("uncloned {workspace} (its members are unknown until it is cloned)")
            })
            .chain(
                standing
                    .unfetched
                    .iter()
                    .map(|unfetched| format!("unfetched {unfetched}")),
            )
            .chain(
                standing
                    .undecided
                    .iter()
                    .map(|undecided| format!("undecided {undecided}")),
            )
            .chain(
                closing
                    .migrated
                    .iter()
                    .map(|migration| format!("migrated {migration}")),
            )
            .chain(
                closing
                    .notices
                    .iter()
                    .map(|notice| format!("notice {notice}")),
            )
            .collect();
        written_down.extend(afterwards.iter().cloned());
        written_down.push(tally.clone());

        let diagnostics = self.board.diagnostics(at);
        let shown: Vec<String> = match &self.screen {
            Screen::Lines(_) => {
                let mut shown: Vec<String> = diagnostics.into_iter().collect();
                shown.append(&mut afterwards);
                shown.push(tally);
                shown
            }
            Screen::Terminal => {
                let mut shown = vec![tally];
                shown.append(&mut afterwards);
                shown.extend(diagnostics);
                shown
            }
        };

        if let Screen::Terminal = self.screen {
            self.progress.set_draw_target(ProgressDrawTarget::hidden());
        }
        self.concluded = true;
        self.show(&shown.join("\n"));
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
