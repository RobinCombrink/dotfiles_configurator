use super::*;

fn failed_with(kind: io::ErrorKind) -> io::Result<String> {
    Err(io::Error::from(kind))
}

#[test]
fn a_file_that_is_not_there_reads_as_absent() {
    assert_eq!(
        present(failed_with(io::ErrorKind::NotFound)).expect("absence is not a failure"),
        None
    );
}

#[test]
fn a_permission_refusal_is_an_error_rather_than_an_absence() {
    let refused = present(failed_with(io::ErrorKind::PermissionDenied))
        .expect_err("a refused read is a failure");

    assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn content_that_does_not_decode_is_an_error_rather_than_an_absence() {
    let undecoded = present(failed_with(io::ErrorKind::InvalidData))
        .expect_err("an undecodable read is a failure");

    assert_eq!(undecoded.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn content_that_was_read_is_present() {
    assert_eq!(
        present(Ok("written".to_owned())).expect("a read that succeeded"),
        Some("written".to_owned())
    );
}
