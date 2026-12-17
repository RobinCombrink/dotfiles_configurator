use std::path::Path;

use super::compare;
use crate::seeders::Fixture;

#[test]
fn the_model_reads_this_workspace_as_cargo_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    let differences = compare(&root).unwrap_or_else(|unanswered| panic!("{unanswered}"));

    assert_eq!(differences, []);
}

#[test]
fn a_workspace_cargo_and_the_model_both_refuse_reads_alike() {
    let fixture = Fixture::new().package(
        "",
        "[package]\nname = \"gate\"\nversion = \"0.1.0\"\nedition = \"1999\"\n",
    );

    let differences = compare(fixture.path()).unwrap_or_else(|unanswered| panic!("{unanswered}"));

    assert!(
        fixture.loaded().is_err(),
        "the model reads an unknown edition"
    );
    assert_eq!(differences, []);
}
