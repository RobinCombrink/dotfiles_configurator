use std::path::Path;

use super::compare;
use crate::WorkingTree;
use crate::seeders::{Fixture, root_cargo_locates_from};
use crate::{source, targets, workspace};

fn workspace_of_this_crate() -> WorkingTree {
    WorkingTree::containing(Path::new(env!("CARGO_MANIFEST_DIR"))).expect("a root is found")
}

#[test]
fn the_root_holding_this_crate_is_the_one_cargo_locates() {
    assert_eq!(
        workspace_of_this_crate().root(),
        root_cargo_locates_from(Path::new(env!("CARGO_MANIFEST_DIR")))
    );
}

#[test]
fn the_model_reads_this_workspace_as_cargo_does() {
    let differences = compare(workspace_of_this_crate().root())
        .unwrap_or_else(|unanswered| panic!("{unanswered}"));

    assert_eq!(differences, []);
}

#[test]
fn every_written_case_but_those_only_the_model_refuses_reads_as_cargo_reads_it() {
    let mut seeding = seeding::seeding!();
    for written in [&targets::tests::WRITTEN[..], &workspace::tests::WRITTEN].concat() {
        let fixture = written(&mut seeding);

        assert_eq!(
            fixture.differences_from_cargo(),
            [],
            "{}",
            fixture.root_manifest()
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
            directory.display()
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
