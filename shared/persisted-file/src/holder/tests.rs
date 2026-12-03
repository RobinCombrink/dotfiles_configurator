use std::time::Duration;

use super::*;

fn holding(process: Option<HolderProcess>) -> Holding {
    Holding::new(
        Holder::new(
            "C:/repositories/billing/.claude/worktrees/lane-12",
            "pre-push gate",
            process,
        ),
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000),
    )
}

#[test]
fn a_recorded_holding_decodes_as_the_holding_it_recorded() {
    let recorded = holding(Some(HolderProcess::new(4242, 133_000_000_000_000_000)));

    let text = text_of(&recorded).expect("a holding encodes");

    assert_eq!(recorded_in(&text), RecordedHolder::Recorded(recorded));
}

#[test]
fn a_holder_whose_process_was_not_read_decodes_without_one() {
    let recorded = holding(None);

    let text = text_of(&recorded).expect("a holding encodes");

    assert_eq!(recorded_in(&text), RecordedHolder::Recorded(recorded));
}

#[test]
fn a_record_that_does_not_decode_reads_as_unrecorded() {
    assert_eq!(recorded_in("{\"holder\": 7}"), RecordedHolder::Unrecorded);
}

#[test]
fn a_record_carrying_a_field_it_does_not_know_reads_as_unrecorded() {
    let text = text_of(&holding(None)).expect("a holding encodes");
    let widened = text.replacen('{', "{\"agent\": \"main\",", 1);

    assert_eq!(recorded_in(&widened), RecordedHolder::Unrecorded);
}

#[test]
fn a_record_of_another_generation_reads_as_unrecorded() {
    let text = text_of(&holding(None)).expect("a holding encodes");
    let other = text.replacen("\"generation\": 1", "\"generation\": 2", 1);
    assert_ne!(other, text);

    assert_eq!(recorded_in(&other), RecordedHolder::Unrecorded);
}

#[test]
fn a_record_that_cannot_be_written_leaves_no_earlier_holder_standing() {
    let removed = std::cell::Cell::new(false);

    written_through(
        Path::new("lock.holder"),
        &holding(None),
        |_, _| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        |_| removed.set(true),
    );

    assert!(removed.get());
}

#[test]
fn a_record_that_is_written_keeps_the_record_it_wrote() {
    let removed = std::cell::Cell::new(false);

    written_through(
        Path::new("lock.holder"),
        &holding(None),
        |_, _| Ok(()),
        |_| removed.set(true),
    );

    assert!(!removed.get());
}

#[test]
fn the_record_lies_beside_the_lock_file_rather_than_inside_it() {
    assert_eq!(
        record_beside(Path::new("common/stop-gate-code.lock")),
        Path::new("common/stop-gate-code.lock.holder")
    );
}
