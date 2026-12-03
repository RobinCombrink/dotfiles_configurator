#![allow(clippy::disallowed_macros)]

use std::path::Path;
use std::time::{Duration, SystemTime};

use child_answer::common_directory::{CommonDirectory, git_common_directory};
use child_answer::git_environment::git_in;
use chrono::{DateTime, TimeZone, Utc};
use clock::FakeClock;
use persisted_file::{
    Contended, Held, Holder, HolderProcess, Lock, RecordedHolder, Section, Store, Tried,
};

#[derive(Debug)]
struct Rebuild;

impl Section for Rebuild {
    const FILE: &'static str = "rebuild.lock";
}

fn nine_o_clock() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 9, 9, 0, 0)
        .single()
        .expect("a valid moment")
}

fn a_clock() -> FakeClock {
    FakeClock::at(nine_o_clock()).0
}

fn holder(running: &str) -> Holder {
    Holder::new(
        "C:/repositories/billing/.claude/worktrees/lane-12",
        running,
        Some(HolderProcess::new(4242, 133_000_000_000_000_000)),
    )
}

fn recorded_holder_of(tried: &Tried<Rebuild>) -> Option<&Holder> {
    match tried {
        Tried::Contended(contended) => match contended.holder() {
            RecordedHolder::Recorded(holding) => Some(holding.holder()),
            RecordedHolder::Unrecorded => None,
        },
        Tried::Held(_) => panic!("expected the section to be contended"),
    }
}

fn agreed(directory: &Path, arguments: &[&str]) {
    git_in(directory, arguments)
        .expect("git is on PATH")
        .required()
        .expect("git agrees");
}

fn common_directory_of_a_new_repository(repository: &Path) -> CommonDirectory {
    agreed(repository, &["init", "--quiet"]);
    git_common_directory(repository).expect("the repository's common git directory")
}

#[test]
fn a_section_is_locked_through_its_file_in_the_common_git_directory() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());

    let lock = Lock::<Rebuild>::in_common_directory(&common);

    assert_eq!(lock.path(), common.as_path().join("rebuild.lock"));
}

#[test]
fn a_section_held_from_one_worktree_is_contended_from_another() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    agreed(
        repository.path(),
        &[
            "-c",
            "user.name=Alice",
            "-c",
            "user.email=alice@example.com",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "first",
        ],
    );
    let linked = repository.path().join("linked");
    agreed(
        repository.path(),
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            &linked.to_string_lossy(),
        ],
    );
    let _held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");

    let from_the_linked_worktree =
        git_common_directory(&linked).expect("the linked worktree's common git directory");
    let tried = Lock::<Rebuild>::in_common_directory(&from_the_linked_worktree)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens");

    assert!(matches!(tried, Tried::Contended(_)), "{tried:?}");
}

#[test]
fn a_contended_section_is_held_once_its_holder_lets_it_go() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");
    let Tried::Contended(contended) = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens")
    else {
        panic!("expected the section to be contended");
    };

    drop(held);
    let _waited = contended.wait(&a_clock()).expect("the section once let go");

    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens");
    assert!(matches!(tried, Tried::Contended(_)), "{tried:?}");
}

#[test]
fn a_section_whose_lock_file_cannot_be_opened_is_unacquirable_naming_it() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let lock_file = common.as_path().join(Rebuild::FILE);
    std::fs::create_dir(&lock_file).expect("a directory in the way");

    let unacquirable = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect_err("a lock file that cannot be opened");

    assert_eq!(unacquirable.path, lock_file);
}

#[test]
fn a_contended_section_names_the_holder_it_recorded() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let _held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");

    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens");

    assert_eq!(recorded_holder_of(&tried), Some(&holder("first")));
}

#[test]
fn a_section_records_the_moment_its_holder_took_it() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let (clock, control) = FakeClock::at(nine_o_clock());
    control.advance(Duration::from_secs(90));
    let _held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &clock)
        .expect("an uncontended lock");

    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens");

    let Tried::Contended(contended) = &tried else {
        panic!("expected the section to be contended");
    };
    let RecordedHolder::Recorded(holding) = contended.holder() else {
        panic!("expected the holder to be recorded");
    };
    assert_eq!(
        holding.since(),
        SystemTime::from(nine_o_clock() + chrono::TimeDelta::seconds(90))
    );
}

#[test]
fn a_contended_section_whose_record_is_gone_reads_as_unrecorded() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let _held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");
    std::fs::remove_file(common.as_path().join("rebuild.lock.holder")).expect("the record");

    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens");

    assert_eq!(recorded_holder_of(&tried), None);
}

#[test]
fn a_released_section_leaves_no_record_behind() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");
    assert!(common.as_path().join("rebuild.lock.holder").is_file());

    drop(held);

    assert!(!common.as_path().join("rebuild.lock.holder").exists());
}

#[test]
fn a_waiter_once_it_holds_the_section_is_the_holder_recorded() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let held = Lock::<Rebuild>::in_common_directory(&common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");
    let Tried::Contended(contended) = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens")
    else {
        panic!("expected the section to be contended");
    };

    drop(held);
    let _waited = contended.wait(&a_clock()).expect("the section once let go");

    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("third"), &a_clock())
        .expect("a lock that opens");
    assert_eq!(recorded_holder_of(&tried), Some(&holder("second")));
}

fn contended_by_first(common: &CommonDirectory) -> (Held<Rebuild>, Contended<Rebuild>) {
    let held = Lock::<Rebuild>::in_common_directory(common)
        .hold(holder("first"), &a_clock())
        .expect("an uncontended lock");
    let Tried::Contended(contended) = Lock::<Rebuild>::in_common_directory(common)
        .try_hold(holder("second"), &a_clock())
        .expect("a lock that opens")
    else {
        panic!("expected the section to be contended");
    };
    (held, contended)
}

#[test]
fn a_waiter_admitted_once_the_section_is_let_go_holds_it_recorded() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let (held, contended) = contended_by_first(&common);

    drop(held);
    let _waited = contended
        .wait_admitted(|| true, &a_clock())
        .expect("the section once let go");

    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("third"), &a_clock())
        .expect("a lock that opens");
    assert_eq!(recorded_holder_of(&tried), Some(&holder("second")));
}

#[test]
fn a_waiter_refused_admission_lets_the_section_go_and_records_nothing() {
    let repository = tempfile::tempdir().expect("a temporary directory");
    let common = common_directory_of_a_new_repository(repository.path());
    let (held, contended) = contended_by_first(&common);

    drop(held);
    let _waited = contended
        .wait_admitted(|| false, &a_clock())
        .expect("the section once let go");

    let record_left = common.as_path().join("rebuild.lock.holder").exists();
    let tried = Lock::<Rebuild>::in_common_directory(&common)
        .try_hold(holder("third"), &a_clock())
        .expect("a lock that opens");
    assert!(!record_left);
    assert!(matches!(tried, Tried::Held(_)), "{tried:?}");
}

#[test]
fn a_held_store_records_no_holder() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let roster = directory.path().join("roster.json");

    let _held: Held<Store> = Lock::beside(&roster).hold().expect("an uncontended lock");

    assert!(!directory.path().join("roster.json.lock.holder").exists());
}
