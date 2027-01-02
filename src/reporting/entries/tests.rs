use {
    super::*,
    crate::{machine::UvObstacle, test_support::Transcript},
    chrono::DateTime,
    clock::{FakeClock, TimeControl},
    configuration::{
        CargoPackage, CargoSource, Package, PackageName, WingetPackage, WingetPackageId,
    },
    indicatif::InMemoryTerm,
    proptest::prelude::*,
};

fn states_shown_in(transcript: &Transcript) -> Vec<(Entry, EntryStatus)> {
    transcript
        .everything_shown()
        .into_iter()
        .filter_map(|reported| match reported {
            Reported::Became(EntryChange { entry, status }) => Some((entry, status)),
            _ => None,
        })
        .collect()
}

fn diagnoses_shown_in(transcript: &Transcript) -> Vec<Diagnosis> {
    transcript
        .everything_shown()
        .into_iter()
        .filter_map(|reported| match reported {
            Reported::Diagnosed(diagnoses) => Some(diagnoses),
            _ => None,
        })
        .flatten()
        .collect()
}

fn only_tally_shown_in(transcript: &Transcript) -> Tally {
    match transcript.everything_shown().as_slice() {
        [Reported::Tallied(tally)] => tally.clone(),
        shown => panic!("{shown:?}"),
    }
}

fn just_started() -> EntryStatus {
    EntryStatus::Running {
        elapsed: Duration::ZERO,
        advance: None,
    }
}

fn converged_in(seconds: u64) -> EntryStatus {
    EntryStatus::Converged {
        took: Duration::from_secs(seconds),
    }
}

fn diagnosed(entry: &Entry, status: EntryStatus, output: &[&str], reason: &str) -> Diagnosis {
    Diagnosis {
        change: EntryChange {
            entry: entry.clone(),
            status,
        },
        output: output.iter().map(|line| (*line).to_owned()).collect(),
        reason: reason.to_owned(),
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

fn written_without_a_terminal(transcript: &Transcript) -> (Presentation<FakeClock>, Instant) {
    let (clock, _) = FakeClock::at(DateTime::UNIX_EPOCH);
    let began = clock.instant();
    let presentation = Presentation::new(
        transcript.screen(),
        MultiProgress::with_draw_target(ProgressDrawTarget::hidden()),
        began,
        clock,
    );
    (presentation, began)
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
fn without_a_terminal_each_state_change_is_shown_as_it_happens() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    let once_started = states_shown_in(&transcript);
    presentation.finished(
        &stop_gate,
        EntryOutcome::Converged,
        began + Duration::from_secs(41),
    );

    assert_eq!(once_started, [(stop_gate.clone(), just_started())]);
    assert_eq!(
        states_shown_in(&transcript),
        [
            (stop_gate.clone(), just_started()),
            (stop_gate, converged_in(41)),
        ]
    );
}

#[test]
fn without_a_terminal_a_run_closes_on_its_diagnoses_then_its_notices_then_its_tally() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let at = |seconds: u64| began + Duration::from_secs(seconds);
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
    let launcher_running = HeldReason::Uv(UvObstacle::LauncherRunning("rg.exe".into()));
    presentation.finished(
        &ripgrep,
        EntryOutcome::Held {
            reason: launcher_running.clone(),
        },
        at(100),
    );
    let shown_before_the_close = transcript.everything_shown().len();
    presentation.concluded(
        Closing {
            converged: 1,
            failed: 1,
            held: 1,
            notices: vec!["open a new shell".to_owned()],
            passes: 2,
            left_standing: Some(StillStanding {
                blocked: vec![(coverage.clone(), "cargo is not on the path".to_owned())],
                ..StillStanding::default()
            }),
            ..Closing::default()
        },
        at(100),
    );

    let shown = transcript.everything_shown();
    let [
        Reported::Became(blocked),
        Reported::Diagnosed(diagnoses),
        Reported::Remarked(remark),
        Reported::Tallied(tally),
    ] = &shown[shown_before_the_close..]
    else {
        panic!("{shown:?}");
    };
    assert_eq!(
        *blocked,
        EntryChange {
            entry: coverage.clone(),
            status: EntryStatus::Blocked
        }
    );
    assert_eq!(
        *diagnoses,
        [
            diagnosed(
                &neovim,
                EntryStatus::Failed,
                &["Installer failed with exit code: 1603"],
                "Could not install Neovim.Neovim"
            ),
            diagnosed(
                &ripgrep,
                EntryStatus::Held,
                &["Replacing rg.exe"],
                &launcher_running.to_string()
            ),
            diagnosed(
                &coverage,
                EntryStatus::Blocked,
                &[],
                "cargo is not on the path"
            ),
        ]
    );
    assert_eq!(*remark, Remark::Noticed("open a new shell".to_owned()));
    assert_eq!(
        *tally,
        Tally {
            converged: 1,
            failed: 1,
            held: 1,
            left_standing: Some(StandingTally {
                blocked: 1,
                ..StandingTally::default()
            }),
            removed: 0,
            migrated: 0,
            passes: 2,
            took: Duration::from_secs(100),
        }
    );
}

fn told_about(count: usize, told: &str) -> Vec<String> {
    (0..count).map(|index| format!("{told} {index}")).collect()
}

fn entries_told_about(count: usize) -> Vec<(Entry, String)> {
    (0..count)
        .map(|index| (link(&format!("link-{index}")), "a reason".to_owned()))
        .collect()
}

proptest! {
    #[test]
    fn a_tally_counts_everything_its_run_closed_on(
        (converged, failed, held, removed, passes) in (0_usize..5, 0_usize..5, 0_usize..5, 0_usize..5, 0_usize..5),
        (blocked, uncloned, unfetched, undecided, did_not_take, migrated) in
            (0_usize..5, 0_usize..5, 0_usize..5, 0_usize..5, 0_usize..5, 0_usize..5),
        seconds in 0_u64..10_000,
    ) {
        let closing = Closing {
            converged,
            failed,
            held,
            removed,
            migrated: told_about(migrated, "migration"),
            notices: Vec::new(),
            passes,
            left_standing: Some(StillStanding {
                blocked: entries_told_about(blocked),
                uncloned: told_about(uncloned, "uncloned"),
                unfetched: told_about(unfetched, "unfetched"),
                undecided: told_about(undecided, "undecided"),
                did_not_take: entries_told_about(did_not_take),
            }),
        };

        prop_assert_eq!(
            closing.tally(Duration::from_secs(seconds)),
            Tally {
                converged,
                failed,
                held,
                left_standing: Some(StandingTally {
                    blocked,
                    uncloned,
                    unfetched,
                    undecided,
                    did_not_take,
                }),
                removed,
                migrated,
                passes,
                took: Duration::from_secs(seconds),
            }
        );
    }
}

#[test]
fn a_run_remarks_on_what_it_left_standing_then_what_it_migrated_then_its_notices() {
    let closing = Closing {
        migrated: vec!["the migration".to_owned()],
        notices: vec!["the notice".to_owned()],
        left_standing: Some(StillStanding {
            uncloned: vec!["the uncloned".to_owned()],
            unfetched: vec!["the unfetched".to_owned()],
            undecided: vec!["the undecided".to_owned()],
            ..StillStanding::default()
        }),
        ..Closing::default()
    };

    assert_eq!(
        closing.remarks(),
        [
            Remark::Uncloned("the uncloned".to_owned()),
            Remark::Unfetched("the unfetched".to_owned()),
            Remark::Undecided("the undecided".to_owned()),
            Remark::Migrated("the migration".to_owned()),
            Remark::Noticed("the notice".to_owned()),
        ]
    );
}

#[test]
fn an_entry_that_converged_but_still_reads_as_drifted_is_reported_as_not_having_taken() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let stop_gate = Entry::new(Lane::Cargo, &cargo_package("stop-gate"));

    presentation.started(&stop_gate, began);
    presentation.finished(&stop_gate, EntryOutcome::Converged, began);
    presentation.concluded(
        Closing {
            converged: 1,
            passes: 1,
            left_standing: Some(StillStanding {
                did_not_take: vec![(stop_gate.clone(), "still at 0.1.0".to_owned())],
                ..StillStanding::default()
            }),
            ..Closing::default()
        },
        began,
    );

    assert_eq!(
        states_shown_in(&transcript),
        [
            (stop_gate.clone(), just_started()),
            (stop_gate.clone(), converged_in(0)),
            (stop_gate.clone(), EntryStatus::DidNotTake),
        ]
    );
    assert_eq!(
        diagnoses_shown_in(&transcript),
        [diagnosed(
            &stop_gate,
            EntryStatus::DidNotTake,
            &[],
            "still at 0.1.0"
        )]
    );
}

#[test]
fn an_entry_that_fails_before_it_starts_is_still_reported_as_failed() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let configurator = Entry::new(Lane::Replacement, &cargo_package("dotfiles_configurator"));

    presentation.finished(&configurator, failed("still behind"), began);

    assert_eq!(
        states_shown_in(&transcript),
        [(configurator, EntryStatus::Failed)]
    );
}

#[test]
fn a_run_that_changed_nothing_still_closes_on_its_tally() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);

    presentation.concluded(
        Closing {
            passes: 1,
            left_standing: Some(StillStanding::default()),
            ..Closing::default()
        },
        began,
    );

    assert_eq!(
        only_tally_shown_in(&transcript),
        Tally {
            converged: 0,
            failed: 0,
            held: 0,
            left_standing: Some(StandingTally::default()),
            removed: 0,
            migrated: 0,
            passes: 1,
            took: Duration::ZERO,
        }
    );
}

#[test]
fn a_run_handed_to_a_newer_build_counts_only_what_it_did_itself() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);

    presentation.concluded(
        Closing {
            converged: 1,
            passes: 1,
            left_standing: None,
            ..Closing::default()
        },
        began,
    );

    assert_eq!(only_tally_shown_in(&transcript).left_standing, None);
}

#[test]
fn a_row_whose_download_has_a_known_size_shows_how_far_it_has_come() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&neovim, began);
    presentation.advanced(&neovim, Some(Advance::of("downloading", 68, Some(200))));

    assert_eq!(
        status_of(&presentation, &neovim, began),
        Some(EntryStatus::Running {
            elapsed: Duration::ZERO,
            advance: Some(Advance {
                verb: "downloading",
                percent: Some(34)
            }),
        })
    );
}

#[test]
fn a_row_whose_download_has_finished_goes_back_to_how_long_it_has_been_running() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&neovim, began);
    presentation.advanced(&neovim, Some(Advance::of("downloading", 68, Some(200))));
    presentation.advanced(&neovim, None);

    assert_eq!(
        status_of(&presentation, &neovim, began),
        Some(just_started())
    );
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

fn elapsed_over(seconds: u64) -> Elapsed {
    Elapsed::from(Duration::from_secs(seconds))
}

proptest! {
    #[test]
    fn a_duration_is_told_in_the_largest_units_it_reaches(
        hours in prop_oneof![Just(0_u64), 1_u64..1_000],
        minutes in prop_oneof![Just(0_u64), 1_u64..60],
        seconds in 0_u64..60,
    ) {
        let total = hours * 3_600 + minutes * 60 + seconds;

        prop_assert_eq!(
            elapsed_over(total),
            match total {
                0..=59 => Elapsed::Seconds(seconds),
                60..=3_599 => Elapsed::Minutes { minutes, seconds },
                _ => Elapsed::Hours { hours, minutes, seconds },
            }
        );
    }
}

#[test]
fn the_last_second_short_of_a_minute_is_told_in_seconds() {
    assert_eq!(elapsed_over(59), Elapsed::Seconds(59));
}

#[test]
fn a_whole_minute_is_told_in_minutes() {
    assert_eq!(
        elapsed_over(60),
        Elapsed::Minutes {
            minutes: 1,
            seconds: 0
        }
    );
}

#[test]
fn the_last_second_short_of_an_hour_is_told_in_minutes() {
    assert_eq!(
        elapsed_over(3_599),
        Elapsed::Minutes {
            minutes: 59,
            seconds: 59
        }
    );
}

#[test]
fn a_whole_hour_is_told_in_hours() {
    assert_eq!(
        elapsed_over(3_600),
        Elapsed::Hours {
            hours: 1,
            minutes: 0,
            seconds: 0
        }
    );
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

proptest! {
    #[test]
    fn of_a_line_redrawn_over_itself_the_last_text_written_is_shown_unchanged(
        parts in proptest::collection::vec(r"[^\p{Cc}]{0,8}", 0..5),
    ) {
        prop_assert_eq!(
            newest_text(&parts.join("\r")),
            parts.into_iter().rfind(|part| !part.is_empty())
        );
    }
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
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let at = |seconds: u64| began + Duration::from_secs(seconds);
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
fn without_a_terminal_a_wait_is_not_shown() {
    let transcript = Transcript::default();
    let (mut presentation, began) = written_without_a_terminal(&transcript);
    let gitconfig = link(".gitconfig");
    let neovim = Entry::new(Lane::Install, &winget_package("Neovim.Neovim"));

    presentation.started(&gitconfig, began);
    presentation.awaiting_elevation(&gitconfig);
    presentation.started(&neovim, began);
    presentation.awaiting_its_lane(&neovim);
    presentation.resumed(&neovim);

    assert_eq!(
        states_shown_in(&transcript),
        [(gitconfig, just_started()), (neovim, just_started())]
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
