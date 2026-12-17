use crate::Host;

use std::path::PathBuf;

use proptest::prelude::*;
use serde_json::json;

use super::*;

const V1_FIXTURE: &str = include_str!("../../fixtures/v1.json");
const V1_READ_AS_V2_FIXTURE: &str = include_str!("../../fixtures/v1-read-as-v2.json");
const V2_FIXTURE: &str = include_str!("../../fixtures/v2.json");

fn fixture(written: &str) -> Value {
    serde_json::from_str(written).expect("a fixture is JSON")
}

fn read(document: Value) -> Result<MachineManifest, serde_json::Error> {
    serde_json::from_value::<EitherGeneration>(document).map(MachineManifest::from)
}

fn v1_document(document: Value) -> v1::Document {
    serde_json::from_value(document).expect("a version 1 document")
}

#[test]
fn a_version_1_manifest_reads_as_its_checked_in_version_2_reading() {
    let reading = read(fixture(V1_FIXTURE)).expect("a version 1 manifest reads");

    assert_eq!(
        serde_json::to_value(&reading).expect("a reading serialises"),
        fixture(V1_READ_AS_V2_FIXTURE)
    );
}

#[test]
fn a_version_2_manifest_reads_as_the_document_it_was_written_from() {
    let reading = read(fixture(V2_FIXTURE)).expect("a version 2 manifest reads");

    assert_eq!(
        serde_json::to_value(&reading).expect("a reading serialises"),
        fixture(V2_FIXTURE)
    );
}

#[test]
fn a_version_1_manifest_naming_its_slots_per_bank_carries_them_forward() {
    let mut naming = fixture(V1_FIXTURE);
    naming["machine"]["slots_per_bank"] = json!(3);

    let reading = MachineManifest::try_from(v1_document(naming)).expect("a forward read");

    assert_eq!(reading.slots_per_bank, SlotsPerBank::Three);
}

#[test]
fn a_version_1_manifest_naming_no_slots_per_bank_reads_as_two() {
    let reading =
        MachineManifest::try_from(v1_document(fixture(V1_FIXTURE))).expect("a forward read");

    assert_eq!(reading.slots_per_bank, SlotsPerBank::Two);
}

#[test]
fn a_version_1_manifest_is_read_as_a_workstation() {
    let reading =
        MachineManifest::try_from(v1_document(fixture(V1_FIXTURE))).expect("a forward read");

    assert_eq!(reading.labels.host, Host::Workstation);
}

#[test]
fn a_version_1_repositories_directory_with_no_rooted_parent_is_refused() {
    let mut topmost = fixture(V1_FIXTURE);
    topmost["machine"]["repositories_directory_path"] = json!("/");

    assert_eq!(
        MachineManifest::try_from(v1_document(topmost)),
        Err(GenerationRefused::NoRootedParent(PathBuf::from("/")))
    );
}

#[test]
fn a_version_1_repositories_root_is_the_directory_above_its_repositories_directory() {
    let mut nested = fixture(V1_FIXTURE);
    nested["machine"]["repositories_directory_path"] = json!("/home/alice/repositories/Work");

    let reading = MachineManifest::try_from(v1_document(nested)).expect("a forward read");

    assert_eq!(
        reading.repositories_root.as_path(),
        std::path::Path::new("/home/alice/repositories")
    );
}

#[test]
fn a_document_naming_no_integer_version_and_a_machine_is_version_1() {
    for version in [None, Some(json!("2")), Some(json!(2.5))] {
        let mut document = fixture(V1_FIXTURE);
        if let Some(version) = version {
            document[VERSION_FIELD] = version;
        }

        assert!(
            matches!(Generation::of(&document), Ok(Generation::One)),
            "{document}"
        );
    }
}

#[test]
fn a_document_naming_version_2_is_version_2() {
    assert!(matches!(
        Generation::of(&fixture(V2_FIXTURE)),
        Ok(Generation::Two)
    ));
}

proptest! {
    #[test]
    fn a_document_naming_a_version_above_2_is_refused_as_too_new(version in 3u64..) {
        let mut document = fixture(V2_FIXTURE);
        document[VERSION_FIELD] = json!(version);

        prop_assert_eq!(
            Generation::of(&document).err(),
            Some(GenerationRefused::TooNew(version))
        );
    }

    #[test]
    fn a_document_naming_an_integer_version_below_2_is_refused_as_malformed(
        version in i64::MIN..2
    ) {
        let mut document = fixture(V1_FIXTURE);
        document[VERSION_FIELD] = json!(version);

        prop_assert_eq!(Generation::of(&document).err(), Some(GenerationRefused::Malformed));
    }
}

#[test]
fn a_document_naming_version_3_is_refused_as_too_new() {
    let mut document = fixture(V2_FIXTURE);
    document[VERSION_FIELD] = json!(3);

    assert_eq!(
        Generation::of(&document).err(),
        Some(GenerationRefused::TooNew(3))
    );
}

#[test]
fn a_document_naming_version_1_is_refused_as_malformed() {
    let mut document = fixture(V1_FIXTURE);
    document[VERSION_FIELD] = json!(1);

    assert_eq!(
        Generation::of(&document).err(),
        Some(GenerationRefused::Malformed)
    );
}

#[test]
fn a_document_naming_neither_an_integer_version_nor_a_machine_is_refused_as_malformed() {
    for document in [json!({}), json!({ "version": "2" }), json!([]), json!(2)] {
        assert_eq!(
            Generation::of(&document).err(),
            Some(GenerationRefused::Malformed),
            "{document}"
        );
    }
}

#[test]
fn a_refused_generation_reaches_the_reader_as_a_data_error() {
    let mut document = fixture(V2_FIXTURE);
    document[VERSION_FIELD] = json!(3);

    let refusal = read(document).expect_err("a manifest too new to read");

    assert!(refusal.is_data(), "{refusal}");
}

#[test]
fn a_version_1_field_that_does_not_fit_is_named_by_its_path_in_the_refusal() {
    let mut misfit = fixture(V1_FIXTURE);
    misfit["machine"]["estates"]["personal"]
        .as_object_mut()
        .expect("an estate object")
        .remove("account");

    let refusal = read(misfit).expect_err("an estate naming no account");

    assert!(
        refusal.to_string().contains("machine.estates.personal"),
        "{refusal}"
    );
}
