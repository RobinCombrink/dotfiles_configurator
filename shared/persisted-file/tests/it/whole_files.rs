use std::io;

use persisted_file::{read_bytes_if_present, read_if_present, write_atomically};

#[test]
fn a_missing_path_on_disk_reads_as_absent_as_text_and_as_bytes() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let missing = directory.path().join("never-written");

    assert_eq!(
        read_if_present(&missing).expect("absence is not a failure"),
        None
    );
    assert_eq!(
        read_bytes_if_present(&missing).expect("absence is not a failure"),
        None
    );
}

#[test]
fn a_file_of_invalid_utf8_is_an_error_as_text() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let undecodable = directory.path().join("undecodable");
    std::fs::write(&undecodable, [0xff, 0xfe, 0xfd]).expect("the bytes are written");

    let failed = read_if_present(&undecodable).expect_err("bytes that are not UTF-8");

    assert_eq!(failed.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn a_reader_racing_a_writer_reads_only_whole_documents() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let document = directory.path().join("roster.json");
    let documents = ["a".repeat(1 << 20), "b".repeat(1 << 19)];
    write_atomically(&document, &documents[0]).expect("the first document");

    let (torn, writes) = std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            (0..200)
                .map(|round| write_atomically(&document, &documents[round % 2]))
                .collect::<io::Result<Vec<()>>>()
                .map(|written| written.len())
        });
        let mut torn = Vec::new();
        while !writer.is_finished() {
            match read_if_present(&document) {
                Ok(Some(read)) if documents.contains(&read) => {}
                Ok(Some(read)) => torn.push(Ok(read.len())),
                Ok(None) => torn.push(Ok(0)),
                Err(unread) => torn.push(Err(unread.kind())),
            }
        }
        (
            torn,
            writer
                .join()
                .expect("the writer")
                .map_err(|unwritten| unwritten.kind()),
        )
    });

    assert_eq!((torn, writes), (Vec::new(), Ok(200)));
}

#[test]
fn a_document_written_leaves_no_other_file_beside_it() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let document = directory.path().join("roster.json");

    write_atomically(&document, "{}").expect("a document");
    write_atomically(&document, "[]").expect("a document");

    let beside: Vec<_> = std::fs::read_dir(directory.path())
        .expect("the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(beside, ["roster.json"]);
}

#[test]
fn a_file_of_invalid_utf8_reads_whole_as_bytes() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let undecodable = directory.path().join("undecodable");
    std::fs::write(&undecodable, [0xff, 0xfe, 0xfd]).expect("the bytes are written");

    assert_eq!(
        read_bytes_if_present(&undecodable).expect("bytes need no decoding"),
        Some(vec![0xff, 0xfe, 0xfd])
    );
}
