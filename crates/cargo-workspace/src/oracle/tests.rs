use std::path::Path;

use super::compare;
use crate::WorkingTree;
use crate::seeders::{Fixture, root_cargo_locates_from};
use crate::{source, targets, workspace};

#[test]
fn the_model_reads_this_workspace_as_cargo_does() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = WorkingTree::containing(here).expect("a root is found");

    let differences = compare(root.root()).unwrap_or_else(|unanswered| panic!("{unanswered}"));

    assert_eq!(root.root(), root_cargo_locates_from(here));
    assert_eq!(differences, []);
}

#[track_caller]
fn manifest_of(fixture: &Fixture) -> String {
    std::fs::read_to_string(fixture.path().join("Cargo.toml")).expect("a manifest at the root")
}

#[test]
fn every_written_case_reads_as_cargo_reads_it() {
    let mut seeding = seeding::seeding!();
    for written in [&targets::tests::WRITTEN[..], &workspace::tests::WRITTEN].concat() {
        let fixture = written(&mut seeding);

        assert_eq!(
            fixture.differences_from_cargo(),
            [],
            "{}",
            manifest_of(&fixture)
        );
    }
    for (written, directory) in source::tests::LOCATED {
        let fixture = written(&mut seeding);
        let directory = fixture.path().join(directory);

        let found = WorkingTree::containing(&directory).expect("a root is found");

        assert_eq!(
            found.root(),
            root_cargo_locates_from(&directory),
            "{}",
            manifest_of(&fixture)
        );
    }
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
