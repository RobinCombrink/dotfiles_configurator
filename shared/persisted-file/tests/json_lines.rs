#![allow(clippy::disallowed_macros)]

use persisted_file::json_lines::{Decoded, Refused, append, read};

fn numbers(_: u64, text: &str) -> Result<Decoded<u32>, std::num::ParseIntError> {
    text.parse().map(Decoded::Record)
}

#[test]
fn a_record_appended_after_a_torn_final_line_reads_back_beside_the_earlier_records() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let log = directory.path().join("log.jsonl");
    std::fs::write(&log, b"1\n{\"torn").expect("the log is written");

    append(&log, &[3]).expect("the record is appended");

    assert_eq!(
        read(&log, numbers)
            .expect("no line refuses the read")
            .expect("the log is there")
            .records,
        [1, 3]
    );
}

#[test]
fn a_file_that_is_not_there_reads_as_absent() {
    let directory = tempfile::tempdir().expect("a temporary directory");

    assert!(matches!(
        read(&directory.path().join("log.jsonl"), numbers),
        Ok(None)
    ));
}

#[test]
fn a_file_that_cannot_be_opened_refuses_the_read() {
    let directory = tempfile::tempdir().expect("a temporary directory");

    assert!(matches!(
        read(directory.path(), numbers),
        Err(Refused::Unread(_))
    ));
}
