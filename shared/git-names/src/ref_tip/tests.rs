use super::*;

const A_COMMIT: &str = "b1e0c6787928148c87dbdd0ce9855b5a60d8d532";

#[test]
fn git_s_all_zero_name_is_no_ref_rather_than_a_commit() {
    assert_eq!(RefTip::try_from(ABSENT), Ok(RefTip::Absent));
}

#[test]
fn a_full_commit_is_the_tip_it_names() {
    assert_eq!(
        RefTip::try_from(A_COMMIT),
        Ok(RefTip::At(Commit::try_from(A_COMMIT).expect("a commit")))
    );
}

#[test]
fn a_spelling_that_is_neither_a_commit_nor_the_all_zero_name_is_refused() {
    let refused = RefTip::try_from("0");

    assert_eq!(
        refused.map_err(|not_a_commit| not_a_commit.spelled().to_owned()),
        Err("0".to_owned())
    );
}

#[test]
fn no_ref_is_written_on_the_wire_as_git_s_all_zero_name() {
    assert_eq!(
        serde_json::to_string(&RefTip::Absent).map_err(|refused| refused.to_string()),
        Ok(format!("\"{ABSENT}\""))
    );
}

#[test]
fn git_s_all_zero_name_on_the_wire_is_read_as_no_ref() {
    assert_eq!(
        serde_json::from_str::<RefTip>(&format!("\"{ABSENT}\""))
            .map_err(|refused| refused.to_string()),
        Ok(RefTip::Absent)
    );
}

#[test]
fn a_commit_on_the_wire_is_read_as_the_tip_it_names() {
    assert_eq!(
        serde_json::from_str::<RefTip>(&format!("\"{A_COMMIT}\""))
            .map_err(|refused| refused.to_string()),
        Ok(RefTip::At(Commit::try_from(A_COMMIT).expect("a commit")))
    );
}
