use super::*;
use crate::seeders::{byte_other_than_a_newline, nul_padding, record, records, version};
use proptest::prelude::*;

fn numbers(_: u64, text: &str) -> Result<Decoded<u32>, std::num::ParseIntError> {
    text.parse().map(Decoded::Record)
}

fn versioned(_: u64, text: &str) -> Result<Decoded<u32>, std::num::ParseIntError> {
    match text.strip_prefix('v').and_then(|rest| rest.split_once(':')) {
        Some((version, _)) => version.parse().map(Decoded::WrittenByAnotherVersion),
        None => numbers(0, text),
    }
}

fn lines_in(bytes: &[u8]) -> Vec<Line<u32>> {
    lines_of(bytes, numbers)
        .collect::<Result<_, _>>()
        .expect("no line refuses")
}

fn read_whole(bytes: &[u8]) -> Read<u32> {
    Read::folded(lines_of(bytes, numbers)).expect("no line refuses the read")
}

#[test]
fn a_line_from_a_version_this_build_does_not_read_refuses_the_read_and_names_its_line() {
    let mut seeding = seeding::seeding!();
    let unread_version = version(&mut seeding);
    let log = format!(
        "{}\nv{unread_version}:{}\n{}\n",
        record(&mut seeding),
        record(&mut seeding),
        record(&mut seeding)
    );

    let refused =
        Read::folded(lines_of(log.as_bytes(), versioned)).expect_err("an unknown version refuses");

    assert!(
        matches!(
            refused,
            Refused::WrittenByAnotherVersion {
                number: 2,
                version,
            } if version == unread_version
        ),
        "{refused:?}"
    );
}

#[test]
fn a_line_that_is_not_utf8_is_one_unreadable_line_among_records() {
    let mut seeding = seeding::seeding!();
    let (before, after) = (record(&mut seeding), record(&mut seeding));
    let log = [
        format!("{before}\n").as_bytes(),
        b"\xff\xfe\n",
        format!("{after}\n").as_bytes(),
    ]
    .concat();

    let read = read_whole(&log);

    assert_eq!(
        (
            read.records,
            read.unreadable.len(),
            read.unreadable[0].number
        ),
        (vec![before, after], 1, 2)
    );
}

#[test]
fn a_line_that_is_not_utf8_is_named_as_not_text() {
    assert!(matches!(
        read_whole(b"\xff\n").unreadable.as_slice(),
        [Unreadable {
            cause: Cause::NotText(_),
            ..
        }]
    ));
}

#[test]
fn a_record_behind_nul_padding_is_marked_as_read_past_padding() {
    let mut seeding = seeding::seeding!();
    let padded = record(&mut seeding);
    let log = [
        nul_padding(&mut seeding),
        format!("{padded}\n").into_bytes(),
    ]
    .concat();

    assert_eq!(lines_in(&log), [Line::PastPadding(padded)]);
}

#[test]
fn a_record_behind_whitespace_alone_is_not_marked_as_past_padding() {
    let mut seeding = seeding::seeding!();
    let indented = record(&mut seeding);

    assert_eq!(
        lines_in(format!("  {indented}\r\n").as_bytes()),
        [Line::Record(indented)]
    );
}

#[test]
fn lines_holding_only_padding_or_whitespace_are_skipped() {
    let mut seeding = seeding::seeding!();
    let kept = record(&mut seeding);
    let log = [
        nul_padding(&mut seeding),
        format!("\n \t\n\n{kept}\n").into_bytes(),
    ]
    .concat();

    assert_eq!(
        read_whole(&log),
        Read {
            records: vec![kept],
            unreadable: Vec::new()
        }
    );
}

#[test]
fn a_line_from_an_unread_version_is_invalid_data_as_an_io_error() {
    let refused = io::Error::from(Refused::WrittenByAnotherVersion {
        number: 3,
        version: 9,
    });

    assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn a_decoder_is_handed_the_number_of_the_line_it_decodes() {
    let read = Read::folded(lines_of(&b"\n7\n"[..], |number, _| {
        Ok::<_, std::convert::Infallible>(Decoded::Record(number))
    }))
    .expect("no line refuses");

    assert_eq!(read.records, [2]);
}

#[test]
fn every_record_read_is_kept_in_the_order_it_was_written() {
    let mut seeding = seeding::seeding!();
    let written = records(&mut seeding);
    let log: String = written.iter().map(|record| format!("{record}\n")).collect();

    assert_eq!(read_whole(log.as_bytes()).records, written);
}

#[test]
fn an_unreadable_line_displays_its_number_and_cause() {
    let unreadable = Unreadable {
        number: 4,
        cause: Cause::Undecodable("expected value".to_owned()),
    };

    assert_eq!(unreadable.to_string(), "line 4: expected value");
}

#[test]
fn appending_no_record_renders_nothing_to_append() {
    assert_eq!(rendered::<u32>(&[]).expect("nothing to serialize"), None);
}

#[test]
fn an_append_to_an_empty_file_starts_with_no_newline() {
    assert!(!ends_unterminated(None));
}

#[test]
fn an_append_to_a_file_ending_in_a_newline_adds_no_blank_line() {
    assert!(!ends_unterminated(Some(b'\n')));
}

#[test]
fn an_append_to_a_file_ending_mid_line_starts_on_a_line_of_its_own() {
    let mut seeding = seeding::seeding!();

    assert!(ends_unterminated(Some(byte_other_than_a_newline(
        &mut seeding
    ))));
}

proptest! {
    #[test]
    fn any_bytes_are_read_with_every_line_a_record_or_named(bytes in any::<Vec<u8>>()) {
        let read = read_whole(&bytes);

        let holding_something = bytes
            .split(|byte| *byte == b'\n')
            .filter(|line| {
                std::str::from_utf8(line).map_or(true, |text| {
                    !text
                        .trim_matches(|character: char| character == '\0' || character.is_whitespace())
                        .is_empty()
                })
            })
            .count();
        prop_assert_eq!(read.records.len() + read.unreadable.len(), holding_something);
    }

    #[test]
    fn a_damaged_line_is_named_and_costs_no_other_record(
        lines in prop::collection::vec(prop::result::maybe_ok(any::<u32>(), "[a-z]{1,8}"), 0..12),
    ) {
        let log: String = lines
            .iter()
            .map(|line| match line {
                Ok(record) => format!("{record}\n"),
                Err(damage) => format!("{damage}\n"),
            })
            .collect();

        let read = read_whole(log.as_bytes());

        let records: Vec<u32> = lines.iter().flatten().copied().collect();
        let damaged: Vec<u64> = lines
            .iter()
            .zip(1..)
            .filter(|(line, _)| line.is_err())
            .map(|(_, number)| number)
            .collect();
        prop_assert_eq!(read.records, records);
        prop_assert_eq!(
            read.unreadable.iter().map(|unreadable| unreadable.number).collect::<Vec<_>>(),
            damaged
        );
    }
}
