use std::path::PathBuf;

use serde::Deserialize;

use super::*;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    tracker: Tracker,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Tracker {
    repository: String,
}

#[test]
fn a_file_that_fits_reads_as_its_type() {
    let declaration = decoded::<Declaration>(r#"{ "tracker": { "repository": "a/b" } }"#)
        .expect("a fitting declaration");
    assert_eq!(declaration.tracker.repository, "a/b");
}

#[test]
fn a_value_that_does_not_fit_names_the_field_it_sits_in() {
    let misfit = decoded::<Declaration>(r#"{ "tracker": { "repository": 7 } }"#)
        .expect_err("a number is no repository");
    assert_eq!(misfit.field, "tracker.repository");
}

#[test]
fn text_after_the_value_refuses_naming_the_whole_file() {
    let misfit = decoded::<Declaration>(r#"{ "tracker": { "repository": "a/b" } } []"#)
        .expect_err("trailing text");
    assert_eq!(misfit.field, ".");
}

fn written(text: &str) -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("declaration.json");
    std::fs::write(&path, text).expect("the declaration is written");
    (directory, path)
}

#[test]
fn a_read_file_that_fits_reads_as_its_type() {
    let (_directory, path) = written(r#"{ "tracker": { "repository": "a/b" } }"#);

    let declaration = read::<Declaration>(path).expect("a fitting declaration");

    assert_eq!(declaration.tracker.repository, "a/b");
}

#[test]
fn a_file_that_is_not_there_is_absent_rather_than_unreadable() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("declaration.json");

    let refusal = read::<Declaration>(path.clone()).expect_err("no declaration");

    let Unread::Absent { path: absent } = &refusal else {
        panic!("a file that is not there was reported as {refusal}");
    };
    assert_eq!(absent, &path);
}

#[test]
fn a_file_that_will_not_open_is_unreadable_rather_than_absent() {
    let directory = tempfile::tempdir().expect("a temporary directory");

    let refusal =
        read::<Declaration>(directory.path().to_path_buf()).expect_err("a directory is no file");

    let Unread::Unreadable { .. } = &refusal else {
        panic!("a directory read as a file was reported as {refusal}");
    };
}

#[test]
fn a_read_file_that_does_not_fit_names_the_file_and_the_field() {
    let (_directory, path) = written(r#"{ "tracker": { "repository": 7 } }"#);

    let refusal = read::<Declaration>(path.clone()).expect_err("a number is no repository");

    let Unread::Malformed { misfit, .. } = &refusal else {
        panic!("a misfit was reported as {refusal}");
    };
    assert_eq!(misfit.field, "tracker.repository");
    assert!(
        refusal.to_string().starts_with(&format!(
            "{} does not fit its schema at field `tracker.repository`: ",
            path.display()
        )),
        "{refusal}"
    );
}

#[cfg(feature = "schema")]
#[test]
fn a_rendered_schema_ends_in_one_newline() {
    assert!(rendered_schema::<String>().ends_with("}\n"));
}
