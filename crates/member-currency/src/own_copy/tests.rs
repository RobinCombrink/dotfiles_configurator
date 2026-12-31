use super::*;
use crate::plan::tests::{commit, content};

type Judged = OwnCopy<String, String>;

fn stamped_with(older: &Commit) -> Option<Stamp<String>> {
    Some(Stamp::Commit(older.clone()))
}

fn never_read<'built>(commit: &Commit) -> Result<Option<&'built Fingerprint>, String> {
    panic!("{commit} was read")
}

fn told(copy: Judged) -> String {
    let OwnCopy::Drifted(drift) = copy else {
        panic!("{copy:?}");
    };
    drift.to_string()
}

#[test]
fn a_binary_stamped_with_the_tracked_commit_is_current_with_nothing_read() {
    let tracked = commit(1);

    let copy: Judged = currency_of(stamped_with(&tracked), &tracked, &content(1), never_read);

    assert_eq!(copy, OwnCopy::Current);
}

#[test]
fn a_binary_that_is_not_there_is_absent_with_nothing_read() {
    let copy: Judged = currency_of(None, &commit(1), &content(1), never_read);

    assert_eq!(copy, OwnCopy::Drifted(CopyDrift::Absent));
}

#[test]
fn a_binary_built_from_equal_content_is_current() {
    let built = content(1);

    let copy: Judged = currency_of(
        stamped_with(&commit(2)),
        &commit(1),
        &content(1),
        |_: &Commit| Ok(Some(&built)),
    );

    assert_eq!(copy, OwnCopy::Current);
}

#[test]
fn a_binary_built_from_other_content_says_so() {
    let built = content(2);

    let copy: Judged = currency_of(
        stamped_with(&commit(2)),
        &commit(1),
        &content(1),
        |_: &Commit| Ok(Some(&built)),
    );

    assert_eq!(
        told(copy),
        "stale: the workspace holds different content for it"
    );
}

#[test]
fn a_binary_built_before_its_member_existed_names_that_commit() {
    let older = commit(2);

    let copy: Judged = currency_of(
        stamped_with(&older),
        &commit(1),
        &content(1),
        |_: &Commit| Ok(None),
    );

    assert_eq!(
        told(copy),
        format!("stale: it reports {older}, where the workspace held no such member")
    );
}

#[test]
fn a_commit_that_could_not_be_read_ends_the_line_with_the_callers_words() {
    let older = commit(2);

    let copy: Judged = currency_of(
        stamped_with(&older),
        &commit(1),
        &content(1),
        |asked: &Commit| Err(format!("{asked} is not in this clone")),
    );

    assert_eq!(
        told(copy),
        format!(
            "stale: it reports {older}, which this clone cannot answer for: {older} is not in \
             this clone"
        )
    );
}

#[test]
fn a_build_that_recorded_no_commit_is_stale() {
    let copy: Judged = currency_of(Some(Stamp::Unrecorded), &commit(1), &content(1), never_read);

    assert_eq!(
        told(copy),
        "stale: it reports a build that recorded no commit"
    );
}
