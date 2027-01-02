use {
    crate::{
        convergence::ChangeSet, currency::this_build, desired_state::ChangeSetResource,
        machine::Exited,
    },
    anyhow::{Context, Result},
    chrono::Local,
    clock::{Clock, SystemClock},
    entries::{Advance, Presentation},
    indicatif::{MultiProgress, ProgressBar, ProgressStyle},
    std::{
        collections::BTreeMap,
        convert::Infallible,
        fmt::Display,
        fs::{self, File, OpenOptions},
        io::{self, Write},
        path::{Path, PathBuf},
        process,
        sync::{
            Arc, Mutex, MutexGuard, PoisonError,
            mpsc::{self, RecvTimeoutError, Sender},
        },
        thread::{self, JoinHandle},
        time::{Duration, Instant, SystemTime},
    },
};

mod entries;
mod objects_received;
mod reported;

pub use {
    entries::{Closing, Entry, EntryOutcome, EntryStatus, Screen, StillStanding},
    objects_received::ObjectsReceived,
    reported::{Audience, Diagnosis, EntryChange, Remark, Reported, Silence, StandingTally, Tally},
};

tokio::task_local! {
    static SPEAKING_FOR: Entry;
}

pub fn entry_of_this_task() -> Option<Entry> {
    SPEAKING_FOR.try_with(Entry::clone).ok()
}

// ADR 0013
const SILENCE_THRESHOLD: Duration = Duration::from_secs(600); // 10 minutes

const RETAINED_RUNS: usize = 20;

const SILENCE_POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Plan,
    Apply,
    Elevated,
}

impl RunKind {
    fn as_file_prefix(self) -> &'static str {
        match self {
            RunKind::Plan => "plan",
            RunKind::Apply => "apply",
            RunKind::Elevated => "elevated",
        }
    }
}

impl Display for RunKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_file_prefix())
    }
}

pub struct RunReport<C: Clock = SystemClock> {
    shared: Arc<Shared<C>>,
    _watchdog: Option<SilenceWatchdog>,
}

impl<C: Clock> std::fmt::Debug for RunReport<C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RunReport")
            .field("log_path", &self.log_path())
            .finish()
    }
}

struct Shared<C: Clock> {
    clock: C,
    log: Mutex<LogFile>,
    progress: MultiProgress,
    presentation: Mutex<Presentation<C>>,
    speakers: Mutex<BTreeMap<Speaker, Activity>>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Speaker {
    Run,
    Entry(Entry),
}

impl Speaker {
    fn of(entry: Option<&Entry>) -> Self {
        match entry {
            Some(entry) => Speaker::Entry(entry.clone()),
            None => Speaker::Run,
        }
    }
}

struct LogFile {
    path: PathBuf,
    file: File,
}

struct Activity {
    label: String,
    voice: Voice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Voice {
    LastHeard(Instant),
    SilenceReported,
}

impl Voice {
    fn listened_for(self, now: Instant) -> (Self, Option<Silence>) {
        let Voice::LastHeard(heard) = self else {
            return (self, None);
        };
        let silence = now.saturating_duration_since(heard);
        match silence < SILENCE_THRESHOLD {
            true => (self, None),
            false => (Voice::SilenceReported, Some(Silence::from(silence))),
        }
    }
}

struct SilenceWatchdog {
    end_of_run: Option<Sender<Infallible>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for SilenceWatchdog {
    fn drop(&mut self) {
        drop(self.end_of_run.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl RunReport {
    pub fn open(tool_directory: &Path, kind: RunKind) -> Result<Self> {
        Self::open_in(&tool_directory.join("logs"), kind)
    }

    pub fn open_in(directory: &Path, kind: RunKind) -> Result<Self> {
        Self::open_showing(directory, kind, Screen::of_this_process())
    }

    pub fn open_showing(directory: &Path, kind: RunKind, screen: Screen) -> Result<Self> {
        Self::open_timed_by(SystemClock, directory, kind, screen)
    }
}

impl<C: Clock> RunReport<C> {
    fn open_timed_by(clock: C, directory: &Path, kind: RunKind, screen: Screen) -> Result<Self> {
        fs::create_dir_all(directory)
            .with_context(|| format!("Could not create {}", directory.display()))?;
        let undiscarded = discard_all_but_newest(directory, RETAINED_RUNS.saturating_sub(1))?;

        let (path, file) = create_log(directory, kind)?;
        let report = Self::new(clock, LogFile { path, file }, screen);
        report.note(&format!("{kind} started by build {}", this_build()));
        for Undiscarded { path, error } in undiscarded {
            report.note(&format!(
                "could not discard old logs at {}: {error}",
                path.display()
            ));
        }
        Ok(report)
    }

    fn new(clock: C, log: LogFile, screen: Screen) -> Self {
        let progress = MultiProgress::with_draw_target(screen.draw_target());
        let shared = Arc::new(Shared {
            log: Mutex::new(log),
            presentation: Mutex::new(Presentation::new(
                screen,
                progress.clone(),
                clock.instant(),
                clock.clone(),
            )),
            clock,
            progress,
            speakers: Mutex::new(BTreeMap::new()),
        });

        Self {
            _watchdog: Some(watch_for_silence(Arc::clone(&shared))),
            shared,
        }
    }

    pub fn log_path(&self) -> PathBuf {
        self.shared.log_path()
    }

    pub fn doing(&self, activity: impl Display) -> Doing<'_, C> {
        self.doing_what_it_reports(&Reported::Said(activity.to_string()))
    }

    pub fn reading(&self, resource: &ChangeSetResource) -> Doing<'_, C> {
        self.doing_what_it_reports(&Reported::Reading(resource.clone()))
    }

    fn doing_what_it_reports(&self, reported: &Reported) -> Doing<'_, C> {
        let label = reported.to_string();
        self.shared.write_down(reported);

        let spinner = ProgressBar::new_spinner().with_message(label.clone());
        let bar = match self.shared.presenting().table_is_live() {
            true => ProgressBar::hidden(),
            false => self.shared.progress.add(spinner),
        };
        bar.set_style(
            ProgressStyle::with_template("{spinner:.green} [{elapsed_precise}] {msg}")
                .unwrap_or_else(|_| ProgressStyle::default_spinner()),
        );
        bar.enable_steady_tick(Duration::from_millis(120));

        self.shared.listening_to(Speaker::Run, label);

        Doing { report: self, bar }
    }

    pub async fn converging<Output>(
        &self,
        entry: &Entry,
        work: impl Future<Output = Output>,
    ) -> Output {
        let now = self.shared.clock.instant();
        let change = self.shared.presenting().started(entry, now);
        self.shared.write_down(&Reported::Became(change));
        self.shared
            .listening_to(Speaker::Entry(entry.clone()), entry.to_string());

        SPEAKING_FOR.scope(entry.clone(), work).await
    }

    pub fn awaiting_its_lane(&self, entry: &Entry) {
        self.note(&format!("{entry}: waiting for its lane"));
        self.shared.presenting().awaiting_its_lane(entry);
        self.shared
            .no_longer_listening_to(&Speaker::Entry(entry.clone()));
    }

    // ADR 0042
    pub fn awaiting_elevation(&self, entry: &Entry, refusal: &str) {
        self.note(&format!(
            "{entry}: waiting for the elevated batch, having been refused: {refusal}"
        ));
        self.shared.presenting().awaiting_elevation(entry);
        self.shared
            .no_longer_listening_to(&Speaker::Entry(entry.clone()));
    }

    pub async fn resuming<Output>(
        &self,
        entry: &Entry,
        work: impl Future<Output = Output>,
    ) -> Output {
        self.note(&format!("{entry}: resumed"));
        self.shared.presenting().resumed(entry);
        self.shared
            .listening_to(Speaker::Entry(entry.clone()), entry.to_string());

        SPEAKING_FOR.scope(entry.clone(), work).await
    }

    pub fn entry_finished(&self, entry: &Entry, outcome: EntryOutcome) {
        self.shared
            .no_longer_listening_to(&Speaker::Entry(entry.clone()));
        let now = self.shared.clock.instant();
        let change = self.shared.presenting().finished(entry, outcome, now);
        self.shared.write_down(&Reported::Became(change));
    }

    pub fn conclude(&self, closing: Closing) {
        let now = self.shared.clock.instant();
        let written_down = self.shared.presenting().concluded(closing, now);
        for reported in written_down {
            self.shared.write_down(&reported);
        }
    }

    pub fn converged(&self, resource: &ChangeSetResource) {
        self.shared
            .write_down(&Reported::Converged(resource.clone()));
    }

    pub fn propose(&self, change_set: &ChangeSet) {
        let proposed = Reported::Proposed(Box::new(change_set.clone()));
        self.shared.write_down(&proposed);
        self.shared.show(&proposed);
    }

    pub fn exited(&self, output: ChildOutput, program: &Path, exited: Exited) {
        let speaking_for = match output {
            ChildOutput::Captured => None,
            ChildOutput::Streamed => entry_of_this_task(),
        };
        let reported = Reported::Exited {
            speaking_for: speaking_for.clone(),
            program: program.to_path_buf(),
            exited,
        };
        self.shared.write_down(&reported);
        if output == ChildOutput::Captured {
            return;
        }

        self.shared.heard_from(&Speaker::of(speaking_for.as_ref()));
        match speaking_for {
            Some(entry) => {
                let line = format!("{} {exited}", program.display());
                self.shared.presenting().spoke(&entry, &line);
            }
            None => self.shared.show(&reported),
        }
    }

    pub fn child_line(&self, speaking_for: Option<&Entry>, line: &str) {
        self.shared.heard_from(&Speaker::of(speaking_for));
        let Some(entry) = speaking_for else {
            self.announce(line);
            return;
        };

        self.note(&format!("{entry}: {line}"));
        self.shared.presenting().spoke(entry, line);
    }

    pub fn captured_output(&self, text: &str) {
        let speaking_for = entry_of_this_task();
        self.shared.heard_from(&Speaker::of(speaking_for.as_ref()));
        for line in text.lines() {
            match &speaking_for {
                Some(entry) => {
                    self.note(&format!("{entry}: {line}"));
                    self.shared.presenting().spoke(entry, line);
                }
                None => self.note(line),
            }
        }
    }

    pub fn advancing(
        &self,
        verb: &'static str,
        subject: impl Display,
        total: Option<u64>,
    ) -> Advancing<C> {
        self.advancing_in(Unit::Bytes, verb, subject, total)
    }

    pub fn receiving_objects(&self, verb: &'static str, subject: impl Display) -> Advancing<C> {
        self.advancing_in(Unit::Objects, verb, subject, None)
    }

    fn advancing_in(
        &self,
        unit: Unit,
        verb: &'static str,
        subject: impl Display,
        total: Option<u64>,
    ) -> Advancing<C> {
        let shown_as = match entry_of_this_task() {
            Some(entry) => {
                self.note(&format!("{entry}: {verb} {subject}"));
                ShownAs::Row(entry)
            }
            None => ShownAs::Bar(self.progress_bar(unit, total, format!("{verb} {subject}"))),
        };
        let advancing = Advancing {
            shared: Arc::clone(&self.shared),
            shown_as,
            unit,
            verb,
            measured: Mutex::new(Measured {
                length: total,
                position: 0,
            }),
        };
        advancing.redraw();
        advancing
    }

    fn progress_bar(&self, unit: Unit, total: Option<u64>, message: String) -> ProgressBar {
        let bar = match total {
            Some(total) => ProgressBar::new(total),
            None => ProgressBar::no_length(),
        };

        self.note(&message);
        self.shared.progress.add(
            bar.with_message(message)
                .with_style(unit.bar_style(total.is_some())),
        )
    }

    pub fn announce(&self, message: &str) {
        self.note(message);
        self.shared.show(&Reported::Said(message.to_owned()));
    }

    pub fn note(&self, message: &str) {
        self.shared.write_down(&Reported::Said(message.to_owned()));
    }
}

impl<C: Clock> Shared<C> {
    fn presenting(&self) -> MutexGuard<'_, Presentation<C>> {
        self.presentation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn listening(&self) -> MutexGuard<'_, BTreeMap<Speaker, Activity>> {
        self.speakers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn listening_to(&self, speaker: Speaker, label: String) {
        let voice = Voice::LastHeard(self.clock.instant());
        self.listening().insert(speaker, Activity { label, voice });
    }

    fn no_longer_listening_to(&self, speaker: &Speaker) {
        self.listening().remove(speaker);
    }

    fn heard_from(&self, speaker: &Speaker) {
        if let Some(activity) = self.listening().get_mut(speaker) {
            activity.voice = Voice::LastHeard(self.clock.instant());
        }
    }

    fn fallen_silent(&self) -> Vec<(String, Silence)> {
        let mut silent = Vec::new();
        for activity in self.listening().values_mut() {
            let (voice, silence) = activity.voice.listened_for(self.clock.instant());
            activity.voice = voice;
            silent.extend(silence.map(|silence| (activity.label.clone(), silence)));
        }
        silent
    }

    fn report_a_silence(&self, label: String, silence: Silence) {
        let silent = Reported::Silent {
            label,
            silence,
            log_path: self.log_path(),
        };
        self.write_down(&silent);
        self.show(&silent);
    }

    fn show(&self, reported: &Reported) {
        self.presenting().show(reported);
    }

    fn write_down(&self, reported: &Reported) {
        {
            let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = writeln!(
                log.file,
                "{} {reported}",
                Local::now().format("%H:%M:%S%.3f")
            );
        }
        self.presenting().logged(reported);
    }

    fn log_path(&self) -> PathBuf {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .path
            .clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildOutput {
    Captured,
    Streamed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Bytes,
    Objects,
}

impl Unit {
    fn bar_style(self, total_is_known: bool) -> ProgressStyle {
        let template = match (self, total_is_known) {
            (Unit::Bytes, true) => {
                "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} {msg}"
            }
            (Unit::Bytes, false) => "{spinner:.green} [{elapsed_precise}] {bytes} {msg}",
            (Unit::Objects, true) => {
                "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} objects {msg}"
            }
            (Unit::Objects, false) => "{spinner:.green} [{elapsed_precise}] {pos} objects {msg}",
        };
        ProgressStyle::with_template(template)
            .unwrap_or_else(|_| ProgressStyle::default_bar())
            .progress_chars("=> ")
    }
}

pub struct Advancing<C: Clock = SystemClock> {
    shared: Arc<Shared<C>>,
    shown_as: ShownAs,
    unit: Unit,
    verb: &'static str,
    measured: Mutex<Measured>,
}

enum ShownAs {
    Row(Entry),
    Bar(ProgressBar),
}

impl ShownAs {
    fn speaker(&self) -> Speaker {
        match self {
            ShownAs::Row(entry) => Speaker::Entry(entry.clone()),
            ShownAs::Bar(_) => Speaker::Run,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Measured {
    length: Option<u64>,
    position: u64,
}

impl<C: Clock> Advancing<C> {
    pub fn advance_by(&self, amount: u64) {
        self.measure(|measured| measured.position += amount);
    }

    pub fn set_length(&self, length: u64) {
        self.measure(|measured| measured.length = Some(length));
    }

    pub fn set_position(&self, position: u64) {
        self.measure(|measured| measured.position = position);
    }

    pub fn finish(&self, finished: String) {
        match &self.shown_as {
            ShownAs::Row(entry) => {
                self.shared.presenting().advanced(entry, None);
                self.shared
                    .write_down(&Reported::Said(format!("{entry}: {finished}")));
            }
            ShownAs::Bar(bar) => bar.finish_with_message(finished),
        }
    }

    fn measure(&self, change: impl FnOnce(&mut Measured)) {
        let advanced = {
            let mut measured = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
            let position_before = measured.position;
            change(&mut measured);
            measured.position != position_before
        };
        if advanced {
            self.shared.heard_from(&self.shown_as.speaker());
        }
        self.redraw();
    }

    fn redraw(&self) {
        let measured = *self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        match &self.shown_as {
            ShownAs::Row(entry) => {
                let advance = Advance::of(self.verb, measured.position, measured.length);
                self.shared.presenting().advanced(entry, Some(advance));
            }
            ShownAs::Bar(bar) => {
                if let Some(length) = measured.length
                    && bar.length() != Some(length)
                {
                    bar.set_length(length);
                    bar.set_style(self.unit.bar_style(true));
                }
                bar.set_position(measured.position);
            }
        }
    }
}

pub struct Doing<'report, C: Clock = SystemClock> {
    report: &'report RunReport<C>,
    bar: ProgressBar,
}

impl<C: Clock> Drop for Doing<'_, C> {
    fn drop(&mut self) {
        self.bar.finish_and_clear();
        self.report.shared.progress.remove(&self.bar);
        self.report.shared.no_longer_listening_to(&Speaker::Run);
    }
}

fn watch_for_silence<C: Clock>(shared: Arc<Shared<C>>) -> SilenceWatchdog {
    let (end_of_run, watched_for) = mpsc::channel();

    let thread = thread::spawn(move || {
        while let Err(RecvTimeoutError::Timeout) = watched_for.recv_timeout(SILENCE_POLL_INTERVAL) {
            for (label, silence) in shared.fallen_silent() {
                shared.report_a_silence(label, silence);
            }
        }
    });

    SilenceWatchdog {
        end_of_run: Some(end_of_run),
        thread: Some(thread),
    }
}

fn create_log(directory: &Path, kind: RunKind) -> Result<(PathBuf, File)> {
    let started = Local::now().format("%Y%m%d-%H%M%S%.3f");
    let process_id = process::id();
    let prefix = kind.as_file_prefix();

    for attempt in 0.. {
        let name = match attempt {
            0 => format!("{prefix}-{started}-{process_id}.log"),
            _ => format!("{prefix}-{started}-{process_id}-{attempt}.log"),
        };
        let path = directory.join(name);

        match OpenOptions::new().create_new(true).append(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(error).with_context(|| format!("Could not create {}", path.display()));
            }
        }
    }

    unreachable!("a free name is always reached")
}

fn is_a_run_log(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "log")
}

#[derive(Debug)]
struct Undiscarded {
    path: PathBuf,
    error: io::Error,
}

impl Undiscarded {
    fn unless_already_gone(path: &Path, error: io::Error) -> Option<Self> {
        (error.kind() != io::ErrorKind::NotFound).then(|| Self {
            path: path.to_path_buf(),
            error,
        })
    }
}

fn discard_all_but_newest(directory: &Path, keep: usize) -> Result<Vec<Undiscarded>> {
    let entries = fs::read_dir(directory)
        .with_context(|| format!("Could not read {}", directory.display()))?;

    let mut undiscarded = Vec::new();
    let mut logs: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(error) => {
                undiscarded.extend(Undiscarded::unless_already_gone(directory, error));
                continue;
            }
        };
        if !is_a_run_log(&path) {
            continue;
        }
        match path.metadata().and_then(|metadata| metadata.modified()) {
            Ok(modified) => logs.push((modified, path)),
            Err(error) => undiscarded.extend(Undiscarded::unless_already_gone(&path, error)),
        }
    }

    logs.sort_by(|left, right| right.cmp(left));

    for (_, path) in logs.into_iter().skip(keep) {
        if let Err(error) = fs::remove_file(&path) {
            undiscarded.extend(Undiscarded::unless_already_gone(&path, error));
        }
    }
    Ok(undiscarded)
}

#[cfg(test)]
mod tests;
