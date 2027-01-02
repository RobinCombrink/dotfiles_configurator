use {super::*, proptest::prelude::*};

proptest! {
    #[test]
    fn a_build_meets_every_generation_up_to_its_own_and_none_beyond_it(
        required in any::<u32>(),
        build in any::<u32>(),
    ) {
        prop_assert_eq!(
            Generation(required).is_met_by(Generation(build)),
            required <= build
        );
    }

    #[test]
    fn every_generation_below_the_oldest_readable_is_outgrown_and_no_other(
        stated in any::<u32>(),
        oldest_readable in any::<u32>(),
    ) {
        prop_assert_eq!(
            Generation(stated).is_outgrown_by(Generation(oldest_readable)),
            stated < oldest_readable
        );
    }

    #[test]
    fn a_generation_is_written_the_way_it_is_read(number in any::<u32>()) {
        let stated = number.to_string();

        prop_assert_eq!(
            Generation::try_from(stated.as_str()).unwrap().to_string(),
            stated
        );
    }

    #[test]
    fn a_generation_reaches_json_as_the_string_a_configuration_states(number in any::<u32>()) {
        let generation = Generation(number);

        let written = serde_json::to_value(generation).unwrap();

        prop_assert_eq!(&written, &serde_json::json!(number.to_string()));
        prop_assert_eq!(
            serde_json::from_value::<Generation>(written).unwrap(),
            generation
        );
    }
}

#[test]
fn the_generation_a_build_is_is_met_by_it() {
    assert!(Generation(7).is_met_by(Generation(7)));
}

#[test]
fn the_generation_after_a_build_is_not_met_by_it() {
    assert!(!Generation(8).is_met_by(Generation(7)));
}

#[test]
fn the_oldest_readable_generation_is_still_one_a_build_reads() {
    assert!(!Generation(7).is_outgrown_by(Generation(7)));
}

#[test]
fn the_generation_before_the_oldest_readable_is_outgrown() {
    assert!(Generation(6).is_outgrown_by(Generation(7)));
}

#[test]
fn a_version_that_is_not_a_whole_number_is_not_a_generation() {
    assert_eq!(
        Generation::try_from("0.1.0"),
        Err(NotAGeneration::NotDigits("0.1.0".to_owned()))
    );
}

#[test]
fn a_version_carrying_a_sign_is_not_a_generation_the_published_schema_would_accept() {
    assert_eq!(
        Generation::try_from("+3"),
        Err(NotAGeneration::NotDigits("+3".to_owned()))
    );
}

#[test]
fn a_version_above_the_largest_generation_is_refused_for_its_size_not_its_shape() {
    assert_eq!(
        Generation::try_from("4294967296"),
        Err(NotAGeneration::TooLarge("4294967296".to_owned()))
    );
}
