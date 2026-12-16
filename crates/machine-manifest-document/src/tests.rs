use serde_json::{Value, json};

use super::*;

fn written() -> Value {
    serde_json::from_str(include_str!("../fixtures/v2.json")).expect("a fixture is JSON")
}

fn decoded(document: Value) -> Result<MachineManifest, serde_json::Error> {
    serde_json::from_value(document)
}

#[test]
fn a_version_2_manifest_carrying_members_no_reader_reads_still_decodes() {
    let mut carrying = written();
    carrying["written_by"] = json!("a later configurator");

    let manifest = decoded(carrying).expect("a manifest with members nobody reads");

    assert_eq!(manifest, decoded(written()).expect("a written manifest"));
}

#[test]
fn a_version_2_manifest_missing_a_field_it_requires_is_refused_naming_it() {
    for field in [
        "version",
        "labels",
        "configuration_sources",
        "repositories_root",
        "estates",
        "slots_per_bank",
    ] {
        let mut missing = written();
        missing
            .as_object_mut()
            .expect("a manifest object")
            .remove(field);

        let refusal = decoded(missing).expect_err("a manifest missing a field");

        assert!(refusal.to_string().contains(field), "{field}: {refusal}");
    }
}

#[test]
fn a_version_2_manifest_naming_a_host_outside_the_closed_set_is_refused() {
    let mut unknown = written();
    unknown["labels"]["host"] = json!("laptop");

    let refusal = decoded(unknown).expect_err("a manifest naming an unknown host");

    assert!(refusal.is_data(), "{refusal}");
}

#[test]
fn a_version_2_manifest_naming_a_relative_repositories_root_is_refused() {
    let mut relative = written();
    relative["repositories_root"] = json!("repositories");

    let refusal = decoded(relative).expect_err("a manifest naming a relative root");

    assert!(refusal.is_data(), "{refusal}");
}

#[test]
fn a_version_2_document_naming_another_version_is_refused() {
    let mut other = written();
    other["version"] = json!(1);

    let refusal = decoded(other).expect_err("a version 2 document naming version 1");

    assert!(refusal.is_data(), "{refusal}");
}

#[test]
fn a_repositories_root_is_rooted_or_it_names_itself_in_its_refusal() {
    assert_eq!(
        RepositoriesRoot::try_from(PathBuf::from("repositories")),
        Err(NotRooted(PathBuf::from("repositories")))
    );
}
