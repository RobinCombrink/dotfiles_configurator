use super::*;

const A_COMMIT: &str = "b1e0c6787928148c87dbdd0ce9855b5a60d8d532";

#[test]
fn a_full_length_lower_case_hexadecimal_string_is_a_commit() {
    assert_eq!(
        Commit::try_from(A_COMMIT),
        Ok(Commit(
            "b1e0c6787928148c87dbdd0ce9855b5a60d8d532".to_owned()
        ))
    );
}

#[test]
fn a_commit_spells_itself_back_exactly_as_it_was_read() {
    let commit = Commit::try_from(A_COMMIT).expect("a full commit");

    assert_eq!(commit.to_string(), A_COMMIT);
}

#[test]
fn an_abbreviated_revision_is_refused_so_two_commits_are_never_compared_at_different_widths() {
    assert_eq!(
        Commit::try_from(&A_COMMIT[..10]),
        Err(NotACommit("b1e0c67879".to_owned()))
    );
}

#[test]
fn an_upper_case_spelling_is_refused_so_one_commit_has_one_spelling() {
    assert_eq!(
        Commit::try_from(A_COMMIT.to_uppercase().as_str()),
        Err(NotACommit(
            "B1E0C6787928148C87DBDD0CE9855B5A60D8D532".to_owned()
        ))
    );
}

#[test]
fn a_string_of_the_right_length_that_is_not_all_hexadecimal_is_refused() {
    let one_letter_off = A_COMMIT.replacen('b', "z", 1);

    assert_eq!(
        Commit::try_from(one_letter_off.as_str()),
        Err(NotACommit(one_letter_off.clone()))
    );
}

#[test]
fn a_branch_name_is_refused_rather_than_read_as_a_commit() {
    assert_eq!(Commit::try_from("main"), Err(NotACommit("main".to_owned())));
}

#[test]
fn a_refusal_names_what_it_was_handed() {
    let refusal = Commit::try_from("main").expect_err("main is not a commit");

    assert_eq!(refusal.to_string(), "\"main\" is not a commit");
}

#[test]
fn a_commit_is_abbreviated_to_its_first_ten_characters() {
    let commit = Commit::try_from(A_COMMIT).expect("a full commit");

    assert_eq!(commit.abbreviated(), "b1e0c67879");
}

#[test]
fn a_commit_is_written_as_its_bare_text() {
    let commit = Commit::try_from(A_COMMIT).expect("a full commit");

    assert_eq!(
        serde_json::to_string(&commit).expect("a commit serializes"),
        format!("\"{A_COMMIT}\"")
    );
}

#[test]
fn a_stored_commit_shorter_than_a_full_one_is_refused_when_read() {
    let refused = serde_json::from_str::<Commit>("\"b1e0c67879\"");

    assert!(
        refused
            .expect_err("a short commit is refused")
            .to_string()
            .contains("is not a commit")
    );
}

#[test]
fn a_stored_full_commit_reads_back_as_the_commit_written() {
    assert_eq!(
        serde_json::from_str::<Commit>(&format!("\"{A_COMMIT}\"")).map_err(|_| ()),
        Commit::try_from(A_COMMIT).map_err(|_| ())
    );
}
