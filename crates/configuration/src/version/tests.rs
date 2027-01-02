use {super::*, proptest::prelude::*};

proptest! {
    #[test]
    fn a_release_tag_and_the_version_a_binary_reports_are_the_same_version(
        spelled in "[0-9].{0,12}",
    ) {
        prop_assert_eq!(
            Version::try_from(format!("v{spelled}").as_str()).unwrap(),
            Version::try_from(spelled.as_str()).unwrap()
        );
    }

    #[test]
    fn a_version_is_kept_whole_however_it_goes_on_after_its_first_digit(
        spelled in "[0-9].{0,12}",
    ) {
        prop_assert_eq!(
            Version::try_from(spelled.as_str()).unwrap().to_string(),
            spelled
        );
    }

    #[test]
    fn a_word_starting_with_no_digit_is_not_a_version(
        word in "([^0-9v].{0,12}|v([^0-9].{0,12})?)?",
    ) {
        prop_assert!(Version::try_from(word.as_str()).is_err());
    }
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
