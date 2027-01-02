use {
    super::*,
    crate::{convergence::Lane, test_support::Transcript},
    chrono::DateTime,
    clock::{FakeClock, TimeControl},
    configuration::{CargoPackage, CargoSource, Package, PackageName, Resource},
    gix::{Count, NestedProgress, Progress, odb::pack::index::write::ProgressId},
    indicatif::{InMemoryTerm, ProgressDrawTarget},
    proptest::prelude::*,
};

#[test]
fn run_logs_are_written_under_logs_beneath_the_tool_directory_it_is_given() {
    let tool_directory = tempfile::tempdir().unwrap();

    let report = RunReport::open(tool_directory.path(), RunKind::Apply).unwrap();

    assert_eq!(
        logs_in(&tool_directory.path().join("logs")),
        vec![report.log_path()]
    );
}

fn logs_in(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| is_a_run_log(path))
        .collect()
}

fn quiet_report(directory: &Path, kind: RunKind) -> RunReport {
    RunReport::open_showing(directory, kind, Screen::Lines(Box::new(std::io::sink()))).unwrap()
}

fn stop_gate() -> Entry {
    Entry::new(
        Lane::Cargo,
        &Resource::Package(Package::Cargo(CargoPackage {
            crate_name: PackageName::try_from("stop-gate").expect("a package name"),
            source: CargoSource::Registry {
                version: configuration::PackageCurrency::Latest,
            },
        })),
    )
}

#[test]
fn two_runs_write_a_log_each_rather_than_interleaving_into_one() {
    let directory = tempfile::tempdir().unwrap();

    let first = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
    let second = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();

    assert_ne!(first.log_path(), second.log_path());
    assert_eq!(logs_in(directory.path()).len(), 2);
}

#[test]
fn every_kind_of_run_names_the_build_that_wrote_its_log_in_the_opening_line() {
    let directory = tempfile::tempdir().unwrap();

    let opening_lines = [RunKind::Plan, RunKind::Apply, RunKind::Elevated].map(|kind| {
        let report = quiet_report(directory.path(), kind);
        let written = fs::read_to_string(report.log_path()).unwrap();
        written.lines().next().unwrap().to_owned()
    });

    for line in opening_lines {
        assert!(line.ends_with(env!("CARGO_PKG_VERSION")), "{line}");
    }
}

fn logged_by_runs(directory: &Path, count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|_| quiet_report(directory, RunKind::Plan).log_path())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn every_run_keeps_its_log_up_to_the_twenty_newest(runs in 0_usize..30) {
        let directory = tempfile::tempdir().unwrap();

        logged_by_runs(directory.path(), runs);

        prop_assert_eq!(logs_in(directory.path()).len(), runs.min(20));
    }
}

#[test]
fn twenty_runs_leave_the_log_of_each() {
    let directory = tempfile::tempdir().unwrap();

    logged_by_runs(directory.path(), 20);

    assert_eq!(logs_in(directory.path()).len(), 20);
}

#[test]
fn the_twenty_first_run_discards_the_oldest_log_alone() {
    let directory = tempfile::tempdir().unwrap();
    let mut kept = logged_by_runs(directory.path(), 20);
    let oldest = kept.remove(7);
    File::options()
        .write(true)
        .open(&oldest)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH)
        .unwrap();

    kept.extend(logged_by_runs(directory.path(), 1));

    let mut left = logs_in(directory.path());
    left.sort();
    kept.sort();
    assert_eq!(left, kept);
}

#[test]
fn an_old_log_that_cannot_be_discarded_is_named_in_the_log_of_the_run_that_tried() {
    let directory = tempfile::tempdir().unwrap();
    let irremovable = directory.path().join("oldest.log");
    fs::create_dir(&irremovable).unwrap();
    fs::write(irremovable.join("held"), "in the way").unwrap();

    for _ in 1..RETAINED_RUNS {
        quiet_report(directory.path(), RunKind::Plan);
    }

    let one_too_many = quiet_report(directory.path(), RunKind::Plan);

    let written = fs::read_to_string(one_too_many.log_path()).unwrap();
    assert!(
        written.contains(&irremovable.display().to_string()),
        "{written}"
    );
}

#[test]
fn an_old_log_another_run_already_discarded_is_no_failure() {
    let path = Path::new("plan-20270101-120000.000-1.log");

    let told = [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied]
        .map(|kind| Undiscarded::unless_already_gone(path, io::Error::from(kind)).is_some());

    assert_eq!(told, [false, true]);
}

#[test]
fn the_log_holds_what_the_run_was_doing_after_the_spinner_has_taken_it_back() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();

    drop(report.doing("installing Neovim"));
    let written = fs::read_to_string(report.log_path()).unwrap();

    assert!(written.contains("installing Neovim"), "{written}");
}

#[test]
fn output_captured_for_parsing_rather_than_shown_still_reaches_the_log() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();

    report.captured_output("Name  Id  Version\nA package  Microsoft.PowerShell  1.0.0");
    let written = fs::read_to_string(report.log_path()).unwrap();

    assert!(written.contains("Microsoft.PowerShell"), "{written}");
}

#[test]
fn a_line_an_entry_child_writes_reaches_the_log_prefixed_with_that_entry() {
    let directory = tempfile::tempdir().unwrap();
    let report = quiet_report(directory.path(), RunKind::Apply);

    report.child_line(Some(&stop_gate()), "Compiling stop-gate v0.1.0");
    let written = fs::read_to_string(report.log_path()).unwrap();

    assert!(
        written.contains("[cargo] stop-gate: Compiling stop-gate v0.1.0"),
        "{written}"
    );
}

#[tokio::test]
async fn output_captured_while_converging_an_entry_reaches_the_log_prefixed_with_it() {
    let directory = tempfile::tempdir().unwrap();
    let report = quiet_report(directory.path(), RunKind::Apply);

    report
        .converging(&stop_gate(), async {
            report.captured_output("stop-gate 0.1.0");
        })
        .await;
    let written = fs::read_to_string(report.log_path()).unwrap();

    assert!(
        written.contains("[cargo] stop-gate: stop-gate 0.1.0"),
        "{written}"
    );
}

#[tokio::test]
async fn an_entry_waiting_for_its_lane_is_not_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());

    report.converging(&stop_gate(), async {}).await;
    report.awaiting_its_lane(&stop_gate());
    time.advance(SILENCE_THRESHOLD);

    assert_eq!(named_as_silent(&report), Vec::<String>::new());
}

#[tokio::test]
async fn an_entry_waiting_for_elevation_is_not_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());

    report.converging(&stop_gate(), async {}).await;
    report.awaiting_elevation(&stop_gate(), "os error 1314");
    time.advance(SILENCE_THRESHOLD);

    assert_eq!(named_as_silent(&report), Vec::<String>::new());
}

#[tokio::test]
async fn an_entry_that_goes_quiet_after_its_lane_reached_it_is_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());
    report.converging(&stop_gate(), async {}).await;
    report.awaiting_its_lane(&stop_gate());

    let silent = report
        .resuming(&stop_gate(), async {
            time.advance(SILENCE_THRESHOLD);
            named_as_silent(&report)
        })
        .await;

    assert_eq!(silent, vec![stop_gate().to_string()]);
}

fn shown_status(report: &RunReport<FakeClock>, entry: &Entry) -> Option<entries::EntryStatus> {
    entries::tests::status_of(
        &report.shared.presenting(),
        entry,
        report.shared.clock.instant(),
    )
}

#[tokio::test]
async fn an_entry_refused_for_elevation_is_shown_waiting_for_elevation() {
    let directory = tempfile::tempdir().unwrap();
    let (report, _) = timed_report(directory.path());

    report.converging(&stop_gate(), async {}).await;
    report.awaiting_elevation(&stop_gate(), "os error 1314");

    assert_eq!(
        shown_status(&report, &stop_gate()),
        Some(entries::EntryStatus::WaitingForElevation)
    );
}

#[tokio::test]
async fn an_entry_fetched_ahead_of_its_lane_is_shown_waiting_for_its_lane() {
    let directory = tempfile::tempdir().unwrap();
    let (report, _) = timed_report(directory.path());

    report.converging(&stop_gate(), async {}).await;
    report.awaiting_its_lane(&stop_gate());

    assert_eq!(
        shown_status(&report, &stop_gate()),
        Some(entries::EntryStatus::WaitingForItsLane)
    );
}

#[tokio::test]
async fn an_entry_resumed_once_its_lane_reaches_it_is_shown_running_again() {
    let directory = tempfile::tempdir().unwrap();
    let (report, _) = timed_report(directory.path());
    report.converging(&stop_gate(), async {}).await;
    report.awaiting_its_lane(&stop_gate());

    let shown = report
        .resuming(&stop_gate(), async { shown_status(&report, &stop_gate()) })
        .await;

    assert!(
        matches!(shown, Some(entries::EntryStatus::Running { .. })),
        "{shown:?}"
    );
}

fn ripgrep() -> Entry {
    Entry::new(
        Lane::Cargo,
        &Resource::Package(Package::Cargo(CargoPackage {
            crate_name: PackageName::try_from("ripgrep").expect("a package name"),
            source: CargoSource::Registry {
                version: configuration::PackageCurrency::Latest,
            },
        })),
    )
}

fn a_moment() -> Instant {
    let (clock, _) = FakeClock::at(DateTime::UNIX_EPOCH);
    clock.instant()
}

#[test]
fn a_silence_is_reported_once_it_lasts_the_threshold_and_not_just_short_of_it() {
    let heard = a_moment();
    let speaking = Voice::LastHeard(heard);
    let just_short = SILENCE_THRESHOLD - Duration::from_nanos(1);

    assert_eq!(
        [just_short, SILENCE_THRESHOLD].map(|silence| speaking.listened_for(heard + silence)),
        [
            (speaking, None),
            (
                Voice::SilenceReported,
                Some(Silence::from(SILENCE_THRESHOLD))
            )
        ]
    );
}

#[test]
fn a_silence_already_reported_is_not_reported_again_however_long_it_lasts() {
    let later = a_moment() + SILENCE_THRESHOLD * 3;

    assert_eq!(
        Voice::SilenceReported.listened_for(later),
        (Voice::SilenceReported, None)
    );
}

fn timed_report(directory: &Path) -> (RunReport<FakeClock>, TimeControl) {
    let (clock, time) = FakeClock::at(DateTime::UNIX_EPOCH);
    let report = RunReport::open_timed_by(
        clock,
        directory,
        RunKind::Apply,
        Screen::Lines(Box::new(std::io::sink())),
    )
    .unwrap();
    (report, time)
}

fn named_as_silent(report: &RunReport<FakeClock>) -> Vec<String> {
    report
        .shared
        .fallen_silent()
        .into_iter()
        .map(|(label, _)| label)
        .collect()
}

#[tokio::test]
async fn of_two_running_entries_only_the_one_that_went_quiet_is_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());
    report.converging(&stop_gate(), async {}).await;
    report.converging(&ripgrep(), async {}).await;
    time.advance(SILENCE_THRESHOLD);

    report.child_line(Some(&stop_gate()), "Compiling stop-gate v0.1.0");

    assert_eq!(named_as_silent(&report), vec![ripgrep().to_string()]);
}

#[tokio::test]
async fn an_entry_whose_download_moves_on_is_not_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());

    let silent = report
        .converging(&ripgrep(), async {
            let progress = report.advancing("downloading", "ripgrep.zip", Some(100));
            time.advance(SILENCE_THRESHOLD);
            progress.advance_by(1);
            named_as_silent(&report)
        })
        .await;

    assert_eq!(silent, Vec::<String>::new());
}

#[tokio::test]
async fn an_entry_whose_download_stands_still_is_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());

    let silent = report
        .converging(&ripgrep(), async {
            let progress = report.advancing("cloning", "Alice/notes", Some(100));
            progress.set_position(40);
            time.advance(SILENCE_THRESHOLD);
            progress.set_position(40);
            named_as_silent(&report)
        })
        .await;

    assert_eq!(silent, vec![ripgrep().to_string()]);
}

#[test]
fn a_run_whose_own_download_moves_on_is_not_named_as_silent() {
    let directory = tempfile::tempdir().unwrap();
    let (report, time) = timed_report(directory.path());
    let _doing = report.doing("reading what the machine already has");
    let progress = report.advancing("downloading", "gh.zip", Some(100));
    time.advance(SILENCE_THRESHOLD);

    progress.advance_by(1);

    assert_eq!(named_as_silent(&report), Vec::<String>::new());
}

#[tokio::test]
async fn output_captured_once_an_entry_resumes_reaches_the_log_prefixed_with_it() {
    let directory = tempfile::tempdir().unwrap();
    let report = quiet_report(directory.path(), RunKind::Apply);
    report.converging(&stop_gate(), async {}).await;
    report.awaiting_its_lane(&stop_gate());

    report
        .resuming(&stop_gate(), async {
            report.captured_output("installed stop-gate");
        })
        .await;
    let written = fs::read_to_string(report.log_path()).unwrap();

    assert!(
        written.contains("[cargo] stop-gate: installed stop-gate"),
        "{written}"
    );
}

fn objects_arriving_under(
    received: &mut ObjectsReceived,
    received_by: impl FnOnce(&mut ObjectsReceived),
) {
    received_by(&mut received.add_child_with_id("indexing", ProgressId::IndexObjects.into()));
}

#[test]
fn objects_received_are_counted_before_and_after_the_remote_names_the_total() {
    let directory = tempfile::tempdir().unwrap();
    let report = quiet_report(directory.path(), RunKind::Apply);
    let terminal = InMemoryTerm::new(4, 200);
    report
        .shared
        .progress
        .set_draw_target(ProgressDrawTarget::term_like(Box::new(terminal.clone())));
    let advancing = Arc::new(report.receiving_objects("cloning", "Alice/notes"));
    let ShownAs::Bar(bar) = &advancing.shown_as else {
        panic!("outside an entry it draws its own bar");
    };
    let drawn = || {
        bar.force_draw();
        terminal.contents()
    };

    objects_arriving_under(
        &mut ObjectsReceived::shown_by(Arc::clone(&advancing)),
        |objects| {
            objects.init(None, gix::progress::count("objects"));
            objects.inc_by(10);
            assert_eq!((bar.position(), bar.length()), (10, None));
            assert!(
                drawn().ends_with("] 10 objects cloning Alice/notes"),
                "{}",
                terminal.contents()
            );

            objects.set_max(Some(40));
            objects.set(20);
            assert_eq!((bar.position(), bar.length()), (20, Some(40)));
            assert!(
                drawn().ends_with("] 20/40 objects cloning Alice/notes"),
                "{}",
                terminal.contents()
            );
        },
    );
}

#[test]
fn what_gix_counts_beside_the_objects_received_moves_no_bar() {
    let directory = tempfile::tempdir().unwrap();
    let report = quiet_report(directory.path(), RunKind::Apply);
    let advancing = Arc::new(report.receiving_objects("cloning", "Alice/notes"));

    let mut received = ObjectsReceived::shown_by(Arc::clone(&advancing));
    received.init(Some(4), gix::progress::steps());
    received.inc();
    let mut decompressed =
        received.add_child_with_id("decompressing", ProgressId::DecompressedBytes.into());
    decompressed.init(Some(9_000), gix::progress::bytes());
    decompressed.inc_by(8_000);

    let ShownAs::Bar(bar) = &advancing.shown_as else {
        panic!("outside an entry it draws its own bar");
    };
    assert_eq!((bar.position(), bar.length()), (0, None));
}

#[test]
fn a_reported_silence_is_written_down_rather_than_only_shown() {
    let directory = tempfile::tempdir().unwrap();
    let transcript = Transcript::default();
    let report =
        RunReport::open_showing(directory.path(), RunKind::Apply, transcript.screen()).unwrap();
    let silence = Silence::from(Duration::from_secs(630));

    report
        .shared
        .report_a_silence("installing cargo-llvm-cov".to_owned(), silence);

    let silences = |reported: Vec<Reported>| -> Vec<(String, Silence, PathBuf)> {
        reported
            .into_iter()
            .filter_map(|reported| match reported {
                Reported::Silent {
                    label,
                    silence,
                    log_path,
                } => Some((label, silence, log_path)),
                _ => None,
            })
            .collect()
    };
    let told = [(
        "installing cargo-llvm-cov".to_owned(),
        silence,
        report.log_path(),
    )];
    assert_eq!(silences(transcript.everything_logged()), told);
    assert_eq!(silences(transcript.everything_shown()), told);
}

proptest! {
    #[test]
    fn a_silence_is_told_in_the_whole_minutes_it_has_lasted(
        minutes in 0_u64..10_000,
        seconds in 0_u64..60,
    ) {
        let silence = Silence::from(Duration::from_secs(minutes * 60 + seconds));

        prop_assert_eq!(silence.whole_minutes(), minutes);
    }
}
