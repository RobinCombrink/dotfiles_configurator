use std::path::Path;

use super::compare;

#[test]
fn the_model_reads_this_workspace_as_cargo_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    let differences = compare(&root).unwrap_or_else(|unanswered| panic!("{unanswered}"));

    assert_eq!(differences, []);
}
