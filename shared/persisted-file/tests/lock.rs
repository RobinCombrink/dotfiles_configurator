#![allow(clippy::disallowed_macros)]

use std::convert::Infallible;
use std::path::Path;

use persisted_file::{Change, Lock, Tried, UpdateRefused};

fn written(text: &str) -> Result<Change<()>, Infallible> {
    Ok(Change::Write(text.to_owned(), ()))
}

#[test]
fn a_lock_already_held_elsewhere_is_contended_rather_than_taken() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");
    let _held = Lock::beside(&store).hold().expect("an uncontended lock");

    let tried = Lock::beside(&store).try_hold().expect("a lock that opens");

    assert!(matches!(tried, Tried::Contended(_)), "{tried:?}");
}

#[test]
fn a_lock_nothing_else_holds_is_taken_at_the_first_try() {
    let directory = tempfile::tempdir().expect("a temporary directory");

    let tried = Lock::beside(&directory.path().join("roster.json"))
        .try_hold()
        .expect("a lock that opens");

    assert!(matches!(tried, Tried::Held(_)), "{tried:?}");
}

#[test]
fn a_contended_lock_is_held_once_its_holder_lets_it_go() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");
    let held = Lock::beside(&store).hold().expect("an uncontended lock");
    let Tried::Contended(contended) = Lock::beside(&store).try_hold().expect("a lock") else {
        panic!("expected the lock to be contended");
    };

    held.update(&store, |_| written("first"))
        .expect("the first holder's update");
    contended
        .wait()
        .expect("the lock once let go")
        .update(&store, |_| written("second"))
        .expect("the second holder's update");

    assert_eq!(
        std::fs::read_to_string(&store).expect("the store"),
        "second"
    );
}

#[test]
fn a_lock_whose_directory_is_missing_creates_it() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("absent").join("roster.json");

    Lock::beside(&store)
        .hold()
        .expect("a lock in a new directory");

    assert!(directory.path().join("absent").is_dir());
}

#[test]
fn a_lock_that_cannot_be_opened_names_its_file() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");
    std::fs::create_dir(store.with_added_extension("lock")).expect("a directory in the way");

    let unacquirable = Lock::beside(&store)
        .hold()
        .expect_err("a lock that cannot open");

    assert_eq!(unacquirable.path, store.with_added_extension("lock"));
}

#[test]
fn a_transform_that_leaves_the_file_writes_nothing() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");

    Lock::beside(&store)
        .hold()
        .expect("an uncontended lock")
        .update(&store, |_| Ok::<_, Infallible>(Change::Leave(())))
        .expect("an update");

    assert!(!store.exists());
}

#[test]
fn a_transform_that_refuses_leaves_the_file_as_it_was() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");
    std::fs::write(&store, "held").expect("a store");

    let refused = Lock::beside(&store)
        .hold()
        .expect("an uncontended lock")
        .update(&store, |_| Err::<Change<()>, _>("no"));

    assert!(matches!(refused, Err(UpdateRefused::Refused("no"))));
    assert_eq!(std::fs::read_to_string(&store).expect("the store"), "held");
}

#[test]
fn a_transform_is_handed_the_text_the_file_holds() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");
    std::fs::write(&store, "held").expect("a store");

    let handed = Lock::beside(&store)
        .hold()
        .expect("an uncontended lock")
        .update(&store, |held| {
            Ok::<_, Infallible>(Change::Leave(held.map(str::to_owned)))
        })
        .expect("an update");

    assert_eq!(handed.as_deref(), Some("held"));
}

#[test]
fn a_file_that_cannot_be_read_refuses_the_update_before_the_transform_runs() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("roster.json");
    std::fs::create_dir(&store).expect("a directory where the store goes");

    let refused = Lock::beside(&store)
        .hold()
        .expect("an uncontended lock")
        .update(&store, |_| -> Result<Change<()>, Infallible> {
            panic!("the transform ran on a file that could not be read")
        });

    assert!(
        matches!(&refused, Err(UpdateRefused::Unreadable { path, .. }) if *path == store),
        "{refused:?}"
    );
}

#[test]
fn a_removed_file_is_gone() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("member.json");
    std::fs::write(&store, "held").expect("a store");

    Lock::beside(&store)
        .hold()
        .expect("an uncontended lock")
        .remove(&store)
        .expect("a removal");

    assert!(!store.exists());
}

#[test]
fn removing_a_file_that_is_not_there_is_no_failure() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("member.json");

    Lock::beside(&store)
        .hold()
        .expect("an uncontended lock")
        .remove(&store)
        .expect("a removal of nothing");
}

#[test]
fn updates_from_parallel_writers_are_every_one_kept() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = directory.path().join("counter");
    let writers = 8;
    let rounds = 25;

    std::thread::scope(|scope| {
        for _ in 0..writers {
            scope.spawn(|| {
                for _ in 0..rounds {
                    counted_once_more(&store);
                }
            });
        }
    });

    assert_eq!(
        std::fs::read_to_string(&store).expect("the counter"),
        (writers * rounds).to_string()
    );
}

fn counted_once_more(store: &Path) {
    Lock::beside(store)
        .hold()
        .expect("a lock")
        .update(store, |held| {
            let counted: u32 = held.map_or(Ok(0), str::parse).expect("a count");
            written(&(counted + 1).to_string())
        })
        .expect("an update");
}
