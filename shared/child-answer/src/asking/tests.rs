use super::*;
use crate::seeders::{answered, invocation, non_zero_exit_code, whitespace, word};

#[test]
fn a_write_that_failed_for_any_reason_but_the_child_stopping_reading_is_not_swallowed() {
    let feeding = Ok(Err(io::Error::from(io::ErrorKind::PermissionDenied)));

    assert_eq!(
        fed(feeding).map_err(|failed| failed.kind()),
        Err(io::ErrorKind::PermissionDenied)
    );
}

#[test]
fn a_feeding_thread_that_panics_is_named_in_the_failure() {
    let feeding = thread::scope(|scope| {
        scope
            .spawn(|| -> io::Result<()> { panic!("the feeder tripped") })
            .join()
    });

    let failed = fed(feeding).unwrap_err();

    assert!(
        failed.to_string().contains("the feeder tripped"),
        "{failed}"
    );
}

fn not_text_after(seeding: &mut seeding::Seeding) -> (String, Vec<u8>) {
    let text = word(seeding);
    let mut said = text.clone().into_bytes();
    said.push(0xff);
    said.extend(word(seeding).into_bytes());
    (text, said)
}

#[test]
fn an_answer_spelled_in_bytes_that_are_not_text_is_refused_rather_than_repaired() {
    let mut seeding = seeding::seeding!();
    let (text, said) = not_text_after(&mut seeding);
    let answered = answered(&invocation(&mut seeding), 0, &said, b"");

    assert_eq!(
        answered.said().map_err(|refusal| refusal.0.valid_up_to()),
        Err(text.len())
    );
}

#[test]
fn a_refusal_to_decode_names_the_byte_it_could_not_read() {
    let mut seeding = seeding::seeding!();
    let (text, said) = not_text_after(&mut seeding);
    let answered = answered(&invocation(&mut seeding), 0, &said, b"");

    let refused = answered.said().unwrap_err();

    assert!(
        refused
            .to_string()
            .contains(&format!("index {}", text.len())),
        "{refused}"
    );
}

#[test]
fn an_answer_that_succeeded_is_kept_whole_when_success_is_required() {
    let mut seeding = seeding::seeding!();
    let said = word(&mut seeding);

    let required = answered(&invocation(&mut seeding), 0, said.as_bytes(), b"").required();

    assert_eq!(
        required
            .map(|answered| answered.stdout)
            .map_err(|refused| refused.to_string()),
        Ok(said.into_bytes())
    );
}

#[test]
fn a_non_zero_exit_is_refused_with_its_status_when_success_is_required() {
    let mut seeding = seeding::seeding!();
    let code = non_zero_exit_code(&mut seeding);

    let required = answered(&invocation(&mut seeding), code, b"", b"").required();

    assert_eq!(
        required
            .map(|answered| answered.stdout)
            .map_err(|refused| refused.status().code()),
        Err(Some(code))
    );
}

#[test]
fn a_refusal_names_the_invocation_that_exited_non_zero() {
    let mut seeding = seeding::seeding!();
    let invocation = invocation(&mut seeding);
    let code = non_zero_exit_code(&mut seeding);

    let refused = answered(&invocation, code, b"", b"")
        .required()
        .unwrap_err();

    assert_eq!(refused.invocation(), invocation.join(" "));
}

#[test]
fn a_refusal_carries_the_complaint_the_child_made() {
    let mut seeding = seeding::seeding!();
    let complaint = word(&mut seeding);
    let complained = format!(
        "{}{complaint}{}",
        whitespace(&mut seeding),
        whitespace(&mut seeding)
    );
    let code = non_zero_exit_code(&mut seeding);

    let refused = answered(&invocation(&mut seeding), code, b"", complained.as_bytes())
        .required()
        .unwrap_err();

    assert_eq!(refused.complaint(), complaint);
}

#[test]
fn a_refusal_reads_as_its_invocation_and_its_complaint() {
    let mut seeding = seeding::seeding!();
    let invocation = invocation(&mut seeding);
    let complaint = word(&mut seeding);
    let code = non_zero_exit_code(&mut seeding);
    let refused = answered(&invocation, code, b"", complaint.as_bytes())
        .required()
        .unwrap_err();

    let read = refused.to_string();

    assert!(
        read.contains(&invocation.join(" ")) && read.ends_with(&format!(": {complaint}")),
        "{read}"
    );
}

#[test]
fn a_complaint_is_read_from_the_stream_the_child_complains_on() {
    let mut seeding = seeding::seeding!();
    let said = word(&mut seeding);
    let complaint = word(&mut seeding);
    let complained = format!(
        "{}{complaint}{}",
        whitespace(&mut seeding),
        whitespace(&mut seeding)
    );

    let answered = answered(
        &invocation(&mut seeding),
        0,
        said.as_bytes(),
        complained.as_bytes(),
    );

    assert_eq!(answered.complaint(), complaint);
}
