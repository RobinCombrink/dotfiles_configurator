use super::*;
use proptest::prelude::*;

const BLOB: &str = "814f4a422927b82f5f8a43f8fab6d3839e3983f2";
const OTHER_BLOB: &str = "2b1ff0e2a8c4d1b0c6f1e5d4a3b2c1d0e9f8a7b6";

fn ordinary(staging: &str, index_mode: &str, worktree_mode: &str, path: &str) -> String {
    format!("1 {staging} N... 100644 {index_mode} {worktree_mode} {OTHER_BLOB} {BLOB} {path}\0")
}

fn touched(said: &str) -> Vec<PathBuf> {
    changes_in(said)
        .expect("a status git prints")
        .iter()
        .flat_map(Change::touched)
        .map(Path::to_path_buf)
        .collect()
}

#[test]
fn an_unstaged_modification_of_content_alone_is_a_change_unless_its_content_is_the_index_blob() {
    let changes = changes_in(&ordinary(".M", "100644", "100644", "src/main.rs")).expect("status");

    assert_eq!(
        (changes[0].path(), changes[0].unless_content_is()),
        (Path::new("src/main.rs"), Some(BLOB))
    );
}

#[test]
fn a_path_staged_as_well_as_modified_is_a_change_whatever_its_content() {
    let changes = changes_in(&ordinary("MM", "100644", "100644", "a.rs")).expect("status");

    assert_eq!(changes[0].unless_content_is(), None);
}

#[test]
fn a_path_whose_mode_moved_is_a_change_whatever_its_content() {
    let changes = changes_in(&ordinary(".M", "100644", "100755", "run.sh")).expect("status");

    assert_eq!(changes[0].unless_content_is(), None);
}

#[test]
fn a_symbolic_link_is_a_change_whatever_its_content() {
    let changes = changes_in(&ordinary(".M", "120000", "120000", "link")).expect("status");

    assert_eq!(changes[0].unless_content_is(), None);
}

#[test]
fn an_untracked_path_keeps_its_spaces() {
    assert_eq!(
        touched("? a new file.txt\0"),
        vec![PathBuf::from("a new file.txt")]
    );
}

#[test]
fn an_ordinary_path_keeps_its_spaces() {
    assert_eq!(
        touched(&ordinary(".M", "100644", "100644", "a b.rs")),
        vec![PathBuf::from("a b.rs")]
    );
}

#[test]
fn a_rename_touches_the_new_path_and_the_old_one() {
    let said = format!("2 R. N... 100644 100644 100644 {BLOB} {BLOB} R100 new.rs\0old.rs\0");

    assert_eq!(
        touched(&said),
        vec![PathBuf::from("new.rs"), PathBuf::from("old.rs")]
    );
}

#[test]
fn a_copy_touches_only_the_new_path() {
    let said = format!(
        "2 C. N... 100644 100644 100644 {BLOB} {BLOB} C75 new.rs\0old.rs\0{}",
        ordinary(".M", "100644", "100644", "other.rs")
    );

    assert_eq!(
        touched(&said),
        vec![PathBuf::from("new.rs"), PathBuf::from("other.rs")]
    );
}

#[test]
fn an_unmerged_path_is_a_change() {
    let said =
        format!("u UU N... 100644 100644 100644 100644 {BLOB} {BLOB} {BLOB} conflicted.rs\0");

    assert_eq!(touched(&said), vec![PathBuf::from("conflicted.rs")]);
}

#[test]
fn a_status_with_nothing_in_it_names_no_change() {
    assert_eq!(changes_in(""), Ok(Vec::new()));
}

#[test]
fn a_record_cut_short_is_unreadable_rather_than_skipped() {
    assert_eq!(
        changes_in("1 .M N...\0"),
        Err(UnreadableStatus {
            record: "1 .M N...".to_owned()
        })
    );
}

#[test]
fn a_rename_without_its_source_is_unreadable() {
    let said = format!("2 R. N... 100644 100644 100644 {BLOB} {BLOB} R100 new.rs\0");

    assert_eq!(
        changes_in(&said),
        Err(UnreadableStatus {
            record: format!("2 R. N... 100644 100644 100644 {BLOB} {BLOB} R100 new.rs")
        })
    );
}

fn a_record_of_fields() -> impl Strategy<Value = Vec<String>> {
    let blobs = |count: usize| vec![BLOB; count].join(" ");
    let modes = |count: usize| vec!["100644"; count].join(" ");
    let ordinary = format!("1 .M N... {} {}", modes(3), blobs(2));
    let moved = format!("2 R. N... {} {} R100", modes(3), blobs(2));
    let unmerged = format!("u UU N... {} {}", modes(4), blobs(3));
    (
        prop::sample::select(vec![ordinary, moved, unmerged]),
        "[a-z]{1,8}\\.rs",
    )
        .prop_map(|(fields, path)| fields.split(' ').map(str::to_owned).chain([path]).collect())
}

fn said_by_git(fields: &[String]) -> String {
    format!("{}\0source.rs\0", fields.join(" "))
}

proptest! {
    #[test]
    fn any_text_is_read_or_refused(said in any::<String>()) {
        let _answered = changes_in(&said);
    }

    #[test]
    fn a_record_missing_any_one_field_is_refused(
        mut fields in a_record_of_fields(),
        lost in any::<prop::sample::Index>(),
    ) {
        fields.remove(lost.index(fields.len()));

        prop_assert_eq!(
            changes_in(&said_by_git(&fields)),
            Err(UnreadableStatus { record: fields.join(" ") })
        );
    }
}
