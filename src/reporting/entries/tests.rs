use {
    super::*,
    crate::{convergence::Impediment, machine::UvObstacle},
    chrono::DateTime,
    clock::{FakeClock, SystemClock, TimeControl},
    configuration::{
        CargoPackage, CargoSource, Package, PackageName, Requirement, WingetPackage,
        WingetPackageId,
    },
    indicatif::InMemoryTerm,
    std::sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
struct Transcript(Arc<Mutex<Vec<u8>>>);

impl Write for Transcript {
    fn write(&mut self, written: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(written);
        Ok(written.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Transcript {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

fn cargo_package(name: &str) -> Resource {
    Resource::Package(Package::Cargo(CargoPackage {
        crate_name: PackageName::try_from(name).expect("a package name"),
        source: CargoSource::Registry {
            version: configuration::PackageCurrency::Latest,
        },
    }))
}

fn winget_package(id: &str) -> Resource {
    Resource::Package(Package::Winget(WingetPackage {
        id: WingetPackageId::from(id),
        version: configuration::PackageCurrency::Latest,
    }))
}

fn written_without_a_terminal(
    transcript: &Transcript,
    began: Instant,
) -> Presentation<SystemClock> {
    Presentation::new(
        Screen::Lines(Box::new(transcript.clone())),
        MultiProgress::with_draw_target(ProgressDrawTarget::hidden()),
        began,
        SystemClock,
    )
}

fn failed(reason: &str) -> EntryOutcome {
    EntryOutcome::Failed {
        reason: reason.to_owned(),
    }
}

#[test]
fn a_refusal_ends_its_entry_failed_with_the_refusal_as_its_reason() {
    let refusal = PrivilegeRefusal::of(
        crate::machine::ElevatedWork::Link {
            link_path: ".gitconfig".into(),
            target_path: "dotfiles/gitconfig/.gitconfig".into(),
        },
        crate::machine::OsError(1314),
    )
    .unwrap();

    assert_eq!(
        Ending::from(EntryOutcome::Refused {
            refusal: refusal.clone()
        }),
        Ending::Failed(refusal.to_string())
    );
}

#[test]
fn without_a_terminal_each_state_change_is_a_line_then_the_diagnostics_then_the_tally() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let at = |seconds: u64| began + Duration::from_secs(seconds);
    let mut presentation = written_without_a_terminal(&transcript, began);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));
    let ripgrep = Entry::new(Lane::Cargo, &cargo_package("ripgrep"));
    let coverage = Entry::new(Lane::Cargo, &cargo_package("cargo-llvm-cov"));

    presentation.started(&stop_gate, at(0));
    presentation.spoke(&stop_gate, "Compiling stop-gate v0.1.0");
    presentation.finished(&stop_gate, EntryOutcome::Converged, at(41));
    presentation.started(&neovim, at(41));
    presentation.spoke(&neovim, "Installer failed with exit code: 1603");
    presentation.finished(&neovim, failed("Could not install Neovim.Neovim"), at(60));
    presentation.started(&ripgrep, at(60));
    presentation.spoke(&ripgrep, "Replacing rg.exe");
    presentation.finished(
        &ripgrep,
        EntryOutcome::Held {
            reason: HeldReason::Uv(UvObstacle::LauncherRunning("rg.exe".into())),
        },
        at(100),
    );
    presentation.concluded(
        Closing {
            converged: 1,
            failed: 1,
            held: 1,
            notices: vec!["open a new shell".to_owned()],
            passes: 2,
            left_standing: Some(StillStanding {
                blocked: vec![(coverage, "cargo is not on the path".to_owned())],
                ..StillStanding::default()
            }),
            ..Closing::default()
        },
        at(100),
    );

    assert_eq!(
        transcript.text(),
        "[cargo] stop-gate: installing\n\
         [cargo] stop-gate: installed 41s\n\
         [install] Neovim.Neovim: installing\n\
         [install] Neovim.Neovim: failed\n\
         [cargo] ripgrep: installing\n\
         [cargo] ripgrep: held\n\
         [cargo] cargo-llvm-cov: blocked\n\
         diagnostics\n\
         [install] Neovim.Neovim: failed\n\
         \x20 Installer failed with exit code: 1603\n\
         \x20 Could not install Neovim.Neovim\n\
         [cargo] ripgrep: held\n\
         \x20 Replacing rg.exe\n\
         \x20 rg.exe is being executed\n\
         [cargo] cargo-llvm-cov: blocked\n\
         \x20 cargo is not on the path\n\
         notice open a new shell\n\
         1 converged, 1 failed, 1 held, 1 still blocked, 0 still uncloned, 0 unfetched, \
         0 undecided, 0 did not take, 0 removed, \
         0 migrated, over 2 pass(es) in 1m40s\n"
    );
}

#[test]
fn a_blocked_entry_is_shown_with_what_blocks_it() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);
    let impediment = Impediment::Absent(Requirement::CargoBinariesOnSearchPath).to_string();

    presentation.concluded(
        Closing {
            left_standing: Some(StillStanding {
                blocked: vec![(
                    Entry::new(Lane::Cargo, &cargo_package("rg")),
                    impediment.clone(),
                )],
                ..StillStanding::default()
            }),
            ..Closing::default()
        },
        began,
    );

    let shown = transcript.text();
    let (_, diagnostics) = shown
        .split_once("\ndiagnostics\n")
        .expect("a run leaving an entry blocked closes on its diagnostics");
    let lines: Vec<&str> = diagnostics.lines().take(2).map(str::trim).collect();
    assert_eq!(lines, ["[cargo] rg: blocked", impediment.as_str()]);
}

#[test]
fn an_entry_that_converged_but_still_reads_as_drifted_is_reported_as_not_having_taken() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    presentation.finished(&stop_gate, EntryOutcome::Converged, began);
    presentation.concluded(
        Closing {
            converged: 1,
            passes: 1,
            left_standing: Some(StillStanding {
                did_not_take: vec![(stop_gate, "still at 0.1.0".to_owned())],
                ..StillStanding::default()
            }),
            ..Closing::default()
        },
        began,
    );

    assert_eq!(
        transcript.text(),
        "[cargo] stop-gate: installing\n\
         [cargo] stop-gate: installed 0s\n\
         [cargo] stop-gate: did not take\n\
         diagnostics\n\
         [cargo] stop-gate: did not take\n\
         \x20 still at 0.1.0\n\
         1 converged, 0 failed, 0 held, 0 still blocked, 0 still uncloned, 0 unfetched, \
         0 undecided, 1 did not take, 0 removed, \
         0 migrated, over 1 pass(es) in 0s\n"
    );
}

#[test]
fn an_entry_that_fails_before_it_starts_is_still_reported_as_failed() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);
    let configurator = Entry::new(Lane::Replacement, &cargo_package("dotfiles_configurator"));

    presentation.finished(&configurator, failed("still behind"), began);

    assert_eq!(transcript.text(), "[self] dotfiles_configurator: failed\n");
}

#[test]
fn a_run_that_changed_nothing_still_closes_on_its_tally() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);

    presentation.concluded(
        Closing {
            passes: 1,
            left_standing: Some(StillStanding::default()),
            ..Closing::default()
        },
        began,
    );

    assert_eq!(
        transcript.text(),
        "0 converged, 0 failed, 0 held, 0 still blocked, 0 still uncloned, 0 unfetched, \
         0 undecided, 0 did not take, 0 removed, \
         0 migrated, over 1 pass(es) in 0s\n"
    );
}

#[test]
fn a_run_handed_to_a_newer_build_counts_only_what_it_did_itself() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);

    presentation.concluded(
        Closing {
            converged: 1,
            passes: 1,
            left_standing: None,
            ..Closing::default()
        },
        began,
    );

    assert_eq!(
        transcript.text(),
        "1 converged, 0 failed, 0 held, 0 removed, 0 migrated, over 1 pass(es) in 0s\n"
    );
}

#[test]
fn a_running_row_on_the_table_shows_how_long_it_has_been_running() {
    let verb = Verb::of(&Subject::Resource(ResourceKind::Package));

    assert_eq!(
        EntryStatus::Running {
            elapsed: Duration::from_secs(41),
            advance: None,
        }
        .on_the_table(verb),
        "installing… 41s"
    );
}

#[test]
fn a_row_whose_download_has_a_known_size_shows_how_far_it_has_come() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&neovim, began);
    presentation.advanced(&neovim, Some(Advance::of("downloading", 68, Some(200))));

    let status = presentation.board.rows[0].status(began);
    assert_eq!(status.on_the_table(neovim.verb()), "downloading 34%");
}

#[test]
fn a_row_whose_download_has_finished_goes_back_to_how_long_it_has_been_running() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&neovim, began);
    presentation.advanced(&neovim, Some(Advance::of("downloading", 68, Some(200))));
    presentation.advanced(&neovim, None);

    let status = presentation.board.rows[0].status(began);
    assert_eq!(status.on_the_table(neovim.verb()), "installing… 0s");
}

#[test]
fn a_download_of_unknown_size_shows_no_percentage() {
    assert_eq!(
        Advance::of("cloning", 68, None),
        Advance {
            verb: "cloning",
            percent: None
        }
    );
}

#[test]
fn a_duration_is_written_in_the_largest_units_it_reaches() {
    assert_eq!(Elapsed(Duration::from_secs(41)).to_string(), "41s");
    assert_eq!(Elapsed(Duration::from_secs(100)).to_string(), "1m40s");
    assert_eq!(Elapsed(Duration::from_secs(3_605)).to_string(), "1h0m5s");
}

pub(in crate::reporting) fn status_of<C: Clock>(
    presentation: &Presentation<C>,
    entry: &Entry,
    now: Instant,
) -> Option<EntryStatus> {
    presentation
        .board
        .rows
        .iter()
        .rfind(|row| row.entry == *entry)
        .map(|row| row.status(now))
}

const WIDE_ENOUGH: u16 = 200;

fn prefix(lane: &str, kind: &str, name: &str) -> String {
    format!("{lane:<12} {kind:<20} {name:<32}")
}

struct Drawn {
    presentation: Presentation<FakeClock>,
    time: TimeControl,
    began: Instant,
}

fn drawn_on(terminal: &InMemoryTerm) -> Drawn {
    let (clock, time) = FakeClock::at(DateTime::UNIX_EPOCH);
    let began = clock.instant();
    Drawn {
        presentation: Presentation::new(
            Screen::Terminal,
            MultiProgress::with_draw_target(ProgressDrawTarget::term_like(Box::new(
                terminal.clone(),
            ))),
            began,
            clock,
        ),
        time,
        began,
    }
}

fn screen_after_the_spinner(
    presentation: &Presentation<FakeClock>,
    terminal: &InMemoryTerm,
) -> String {
    for (_, row) in &presentation.table {
        row.disable_steady_tick();
    }
    for (_, row) in &presentation.table {
        row.force_draw();
    }
    terminal
        .contents()
        .split_once(' ')
        .map(|(_, after)| after.to_owned())
        .unwrap_or_default()
}

fn link(name: &str) -> Entry {
    Entry::resource(Lane::Instant, ResourceKind::Symlink, name.to_owned())
}

#[test]
fn a_running_row_shows_the_latest_line_its_child_emitted_after_its_timer() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        time,
        began,
    } = drawn_on(&terminal);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    time.advance(Duration::from_secs(72));
    presentation.spoke(&stop_gate, "Compiling serde v1.0.219");

    assert_eq!(
        screen_after_the_spinner(&presentation, &terminal),
        format!(
            "{} installing… 1m12s  Compiling serde v1.0.219",
            prefix("cargo", "package", "stop-gate")
        )
    );
}

#[test]
fn a_running_rows_timer_moves_on_as_time_passes_between_two_draws() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        time,
        began,
    } = drawn_on(&terminal);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    let first = screen_after_the_spinner(&presentation, &terminal);
    time.advance(Duration::from_secs(41));
    let second = screen_after_the_spinner(&presentation, &terminal);

    assert_eq!(
        (first, second),
        (
            format!("{} installing… 0s", prefix("cargo", "package", "stop-gate")),
            format!(
                "{} installing… 41s",
                prefix("cargo", "package", "stop-gate")
            )
        )
    );
}

#[test]
fn a_running_row_replaces_its_child_line_with_each_line_that_arrives() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        began,
        ..
    } = drawn_on(&terminal);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    presentation.spoke(&stop_gate, "Compiling serde v1.0.219");
    presentation.spoke(&stop_gate, "Compiling stop-gate v0.1.0");

    assert_eq!(
        screen_after_the_spinner(&presentation, &terminal),
        format!(
            "{} installing… 0s  Compiling stop-gate v0.1.0",
            prefix("cargo", "package", "stop-gate")
        )
    );
}

const CUT_WIDTH: u16 = 120;

fn drawn_with_a_child_line_at_the_cut_width(line: &str) -> String {
    let terminal = InMemoryTerm::new(4, CUT_WIDTH);
    let Drawn {
        mut presentation,
        began,
        ..
    } = drawn_on(&terminal);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    presentation.spoke(&stop_gate, line);
    screen_after_the_spinner(&presentation, &terminal)
}

fn before_the_child_line() -> String {
    format!(
        "{} installing… 0s  ",
        prefix("cargo", "package", "stop-gate")
    )
}

fn columns_left_for_the_child_line() -> usize {
    let spinner_and_space = 2;
    usize::from(CUT_WIDTH) - spinner_and_space - before_the_child_line().chars().count()
}

#[test]
fn a_child_line_wider_than_the_terminal_is_cut_at_its_width() {
    let line = format!("Compiling {}", "a".repeat(usize::from(CUT_WIDTH)));

    assert_eq!(
        drawn_with_a_child_line_at_the_cut_width(&line),
        format!(
            "{}{}",
            before_the_child_line(),
            line.chars()
                .take(columns_left_for_the_child_line())
                .collect::<String>()
        )
    );
}

#[test]
fn a_child_line_of_block_characters_is_cut_at_the_terminals_width_in_columns() {
    let line = "█".repeat(usize::from(CUT_WIDTH));

    assert_eq!(
        drawn_with_a_child_line_at_the_cut_width(&line),
        format!(
            "{}{}",
            before_the_child_line(),
            "█".repeat(columns_left_for_the_child_line())
        )
    );
}

#[test]
fn a_child_line_of_accented_characters_is_cut_at_the_terminals_width_in_columns() {
    let line = "é".repeat(usize::from(CUT_WIDTH));

    assert_eq!(
        drawn_with_a_child_line_at_the_cut_width(&line),
        format!(
            "{}{}",
            before_the_child_line(),
            "é".repeat(columns_left_for_the_child_line())
        )
    );
}

#[test]
fn a_child_line_of_double_width_characters_is_cut_without_splitting_one() {
    let line = "漢".repeat(usize::from(CUT_WIDTH));

    assert_eq!(
        drawn_with_a_child_line_at_the_cut_width(&line),
        format!(
            "{}{}",
            before_the_child_line(),
            "漢".repeat(columns_left_for_the_child_line() / 2)
        )
    );
}

#[test]
fn a_child_line_redrawn_over_itself_shows_only_its_newest_text_on_the_row() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        began,
        ..
    } = drawn_on(&terminal);
    let build = Entry::workspace_build("tools");

    presentation.started(&build, began);
    presentation.spoke(
        &build,
        "Updating files:  39% (1494/3796)\rUpdating files:  40% (1519/3796)\r",
    );

    assert_eq!(
        screen_after_the_spinner(&presentation, &terminal),
        format!(
            "{} building… 0s  Updating files:  40% (1519/3796)",
            prefix("cargo", "workspace build", "build")
        )
    );
}

#[test]
fn of_a_line_redrawn_several_times_the_newest_text_is_shown() {
    assert_eq!(
        newest_text("Receiving objects:  10%\rReceiving objects:  55%\rReceiving objects: 100%"),
        Some("Receiving objects: 100%".to_owned())
    );
}

#[test]
fn a_line_ending_in_a_carriage_return_shows_the_text_before_it() {
    assert_eq!(
        newest_text("Resolving deltas:  50%\rResolving deltas: 100%\r"),
        Some("Resolving deltas: 100%".to_owned())
    );
}

#[test]
fn a_line_of_nothing_but_carriage_returns_shows_no_text() {
    assert_eq!(newest_text("\r\r"), None);
}

#[test]
fn control_characters_are_left_out_of_the_shown_text() {
    assert_eq!(
        newest_text("\u{1b}[1mCompiling\u{7}\tserde"),
        Some("Compiling serde".to_owned())
    );
}

#[test]
fn a_tab_is_shown_as_one_space() {
    assert_eq!(newest_text("name\t1.2.3"), Some("name 1.2.3".to_owned()));
}

#[test]
fn an_escape_sequence_is_left_out_of_the_shown_text_whole() {
    assert_eq!(
        newest_text("\u{1b}[33;1mWARNING: careful\u{1b}[0m"),
        Some("WARNING: careful".to_owned())
    );
}

#[test]
fn a_part_holding_only_a_reset_code_leaves_the_text_before_it_shown() {
    assert_eq!(
        newest_text("\u{1b}[33;1mWARNING: careful\r\u{1b}[0m"),
        Some("WARNING: careful".to_owned())
    );
}

#[test]
fn block_characters_are_shown_as_they_were_written() {
    assert_eq!(
        newest_text("██▌      25%\r█████▏   60%"),
        Some("█████▏   60%".to_owned())
    );
}

#[test]
fn accented_characters_are_shown_as_they_were_written() {
    assert_eq!(
        newest_text("Téléchargement\rTéléchargé café"),
        Some("Téléchargé café".to_owned())
    );
}

#[test]
fn double_width_characters_are_shown_as_they_were_written() {
    assert_eq!(
        newest_text("ダウンロード中\rダウンロード完了 漢字"),
        Some("ダウンロード完了 漢字".to_owned())
    );
}

#[test]
fn a_row_refused_for_elevation_reads_waiting_for_elevation_with_no_timer_or_child_line() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        time,
        began,
    } = drawn_on(&terminal);
    let gitconfig = link(".gitconfig");

    presentation.started(&gitconfig, began);
    presentation.spoke(&gitconfig, "A required privilege is not held by the client");
    presentation.awaiting_elevation(&gitconfig);
    time.advance(Duration::from_secs(200));

    assert_eq!(
        screen_after_the_spinner(&presentation, &terminal),
        format!(
            "{} waiting for elevation",
            prefix("instant", "symlink", ".gitconfig")
        )
    );
}

#[test]
fn a_row_waiting_for_its_lane_reads_waiting_for_its_lane_with_no_timer_or_child_line() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        time,
        began,
    } = drawn_on(&terminal);
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&neovim, began);
    presentation.spoke(&neovim, "Downloaded nvim-win64.msi");
    presentation.awaiting_its_lane(&neovim);
    time.advance(Duration::from_secs(200));

    assert_eq!(
        screen_after_the_spinner(&presentation, &terminal),
        format!(
            "{} waiting for its lane",
            prefix("install", "package", "Neovim.Neovim")
        )
    );
}

#[test]
fn a_row_its_lane_has_reached_shows_its_timer_again() {
    let terminal = InMemoryTerm::new(4, WIDE_ENOUGH);
    let Drawn {
        mut presentation,
        time,
        began,
    } = drawn_on(&terminal);
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&neovim, began);
    presentation.awaiting_its_lane(&neovim);
    time.advance(Duration::from_secs(200));
    presentation.resumed(&neovim);

    assert_eq!(
        screen_after_the_spinner(&presentation, &terminal),
        format!(
            "{} installing… 3m20s",
            prefix("install", "package", "Neovim.Neovim")
        )
    );
}

#[test]
fn a_settled_rows_elapsed_time_runs_from_its_start_through_its_wait_for_elevation() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let at = |seconds: u64| began + Duration::from_secs(seconds);
    let mut presentation = written_without_a_terminal(&transcript, began);
    let gitconfig = link(".gitconfig");

    presentation.started(&gitconfig, at(10));
    presentation.awaiting_elevation(&gitconfig);
    presentation.finished(&gitconfig, EntryOutcome::Converged, at(100));

    assert_eq!(
        status_of(&presentation, &gitconfig, at(100)),
        Some(EntryStatus::Converged {
            took: Duration::from_secs(90)
        })
    );
}

#[test]
fn without_a_terminal_a_wait_writes_no_line() {
    let transcript = Transcript::default();
    let began = Instant::now();
    let mut presentation = written_without_a_terminal(&transcript, began);
    let gitconfig = link(".gitconfig");
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&gitconfig, began);
    presentation.awaiting_elevation(&gitconfig);
    presentation.started(&neovim, began);
    presentation.awaiting_its_lane(&neovim);
    presentation.resumed(&neovim);

    assert_eq!(
        transcript.text(),
        "[instant] .gitconfig: linking\n\
         [install] Neovim.Neovim: installing\n"
    );
}

#[test]
fn a_run_without_a_terminal_draws_no_progress_bars() {
    assert!(
        Screen::Lines(Box::new(io::sink()))
            .draw_target()
            .is_hidden()
    );
}
