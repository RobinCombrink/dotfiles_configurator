use super::*;

#[test]
fn a_release_tag_and_the_version_a_binary_reports_are_the_same_version() {
    assert_eq!(
        Version::try_from("v3.2.0").unwrap(),
        Version::try_from("3.2.0").unwrap()
    );
}

#[test]
fn a_version_carrying_more_than_three_numbers_is_kept_whole() {
    assert_eq!(
        Version::try_from("2.52.0.windows.1").unwrap().to_string(),
        "2.52.0.windows.1"
    );
}

#[test]
fn the_version_a_build_stamps_when_nothing_overrides_it_is_no_release() {
    assert_ne!(
        Version::try_from("0.0.0-dev").unwrap(),
        Version::try_from("v0.0.0").unwrap()
    );
}

#[test]
fn a_word_that_is_not_a_version_is_refused_by_naming_what_it_was() {
    let refusal = Version::try_from("version").unwrap_err();

    assert!(refusal.contains("version"), "{refusal}");
}

#[test]
fn a_date_printed_beside_a_version_is_not_itself_a_version() {
    assert!(Version::try_from("(2025-09-23)").is_err());
}
