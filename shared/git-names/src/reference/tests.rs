use super::*;

fn refused_because(spelled: &str) -> Result<BranchName, FormatRule> {
    BranchName::try_from(spelled).map_err(|refused| refused.because)
}

#[test]
fn a_name_breaking_no_rule_is_a_branch_name() {
    assert_eq!(
        BranchName::try_from("feature/lane-1003.v2").map(String::from),
        Ok("feature/lane-1003.v2".to_owned())
    );
}

#[test]
fn an_empty_name_is_not_a_branch_name() {
    assert_eq!(refused_because(""), Err(FormatRule::Empty));
}

#[test]
fn a_name_holding_two_dots_is_not_a_branch_name() {
    assert_eq!(refused_because("main..ledger"), Err(FormatRule::TwoDots));
}

#[test]
fn a_name_holding_a_space_is_not_a_branch_name() {
    assert_eq!(
        refused_because("the ledger"),
        Err(FormatRule::ControlOrSpace)
    );
}

#[test]
fn a_name_holding_a_control_character_is_not_a_branch_name() {
    assert_eq!(
        refused_because("ledger\t2"),
        Err(FormatRule::ControlOrSpace)
    );
}

#[test]
fn a_name_holding_the_delete_character_is_not_a_branch_name() {
    assert_eq!(
        refused_because("ledger\u{7f}"),
        Err(FormatRule::ControlOrSpace)
    );
}

#[test]
fn a_name_holding_any_character_git_forbids_in_a_ref_is_not_a_branch_name() {
    let refused: Vec<Result<BranchName, FormatRule>> = FORBIDDEN
        .iter()
        .map(|forbidden| refused_because(&format!("ledger{forbidden}2")))
        .collect();

    assert_eq!(
        refused,
        FORBIDDEN
            .iter()
            .map(|forbidden| Err(FormatRule::Forbidden(*forbidden)))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_name_beginning_with_a_dash_is_not_a_branch_name() {
    assert_eq!(refused_because("-ledger"), Err(FormatRule::LeadingDash));
}

#[test]
fn a_name_ending_with_a_slash_is_not_a_branch_name() {
    assert_eq!(refused_because("ledger/"), Err(FormatRule::TrailingSlash));
}

#[test]
fn a_name_ending_with_dot_lock_is_not_a_branch_name() {
    assert_eq!(
        refused_because("ledger.lock"),
        Err(FormatRule::TrailingLock)
    );
}

#[test]
fn a_name_holding_an_at_sign_before_a_brace_is_not_a_branch_name() {
    assert_eq!(refused_because("ledger@{1}"), Err(FormatRule::AtBrace));
}

#[test]
fn an_at_sign_not_before_a_brace_is_allowed_in_a_branch_name() {
    assert!(BranchName::try_from("alice@ledger").is_ok());
}

#[test]
fn a_refusal_names_the_name_and_the_rule_it_broke() {
    let refused = BranchName::try_from("-ledger").expect_err("a leading dash is refused");

    assert_eq!(
        refused.to_string(),
        "\"-ledger\" is not a branch name: it begins with `-`"
    );
}

#[test]
fn a_branch_name_is_written_as_its_bare_text() {
    let branch = BranchName::try_from("lane-1003").expect("a branch name");

    assert_eq!(
        serde_json::to_string(&branch).expect("a branch name serializes"),
        "\"lane-1003\""
    );
}

#[test]
fn a_stored_branch_name_breaking_a_rule_is_refused_when_read() {
    assert!(serde_json::from_str::<BranchName>("\"lane..1003\"").is_err());
}

#[test]
fn a_stored_branch_name_reads_back_as_the_name_written() {
    assert_eq!(
        serde_json::from_str::<BranchName>("\"lane-1003\"").map_err(|_| ()),
        BranchName::try_from("lane-1003").map_err(|_| ())
    );
}

#[test]
fn a_ref_outside_refs_is_refused() {
    assert_eq!(
        RefName::try_from("heads/ledger").map_err(|refused| refused.because),
        Err(RefNameRule::OutsideRefs)
    );
}

#[test]
fn a_ref_breaking_a_branch_name_rule_is_refused_naming_that_rule() {
    assert_eq!(
        RefName::try_from("refs/heads/ledger.lock").map_err(|refused| refused.because),
        Err(RefNameRule::Format(FormatRule::TrailingLock))
    );
}

#[test]
fn a_branch_names_the_local_ref_it_is_kept_under() {
    let branch = BranchName::try_from("ledger").expect("a branch name");

    assert_eq!(branch.local_reference().as_str(), "refs/heads/ledger");
}

#[test]
fn a_branch_names_the_ref_a_remote_s_copy_of_it_is_kept_under() {
    let branch = BranchName::try_from("ledger").expect("a branch name");

    assert_eq!(
        branch.remote_reference(&RemoteName::origin()).as_str(),
        "refs/remotes/origin/ledger"
    );
}

#[test]
fn a_local_ref_names_the_branch_it_points_at() {
    let reference = RefName::try_from("refs/heads/heads/ledger").expect("a ref");

    assert_eq!(
        reference.local_branch(),
        Some(BranchName("heads/ledger".to_owned()))
    );
}

#[test]
fn a_tag_names_no_local_branch() {
    let reference = RefName::try_from("refs/tags/ledger").expect("a ref");

    assert_eq!(reference.local_branch(), None);
}

#[test]
fn a_remote_ref_names_the_branch_it_copies() {
    let reference = RefName::try_from("refs/remotes/origin/ledger").expect("a ref");

    assert_eq!(
        reference.remote_branch(&RemoteName::origin()),
        Some(BranchName("ledger".to_owned()))
    );
}

#[test]
fn a_remote_s_head_is_the_ref_naming_its_default_branch() {
    let upstream = RemoteName::try_from("upstream").expect("a remote name");

    assert_eq!(
        RefName::remote_head(&upstream),
        RefName::try_from("refs/remotes/upstream/HEAD").expect("a ref")
    );
}

#[test]
fn a_ref_beneath_another_remote_names_no_branch_of_this_one() {
    let reference = RefName::try_from("refs/remotes/originals/ledger").expect("a ref");

    assert_eq!(reference.remote_branch(&RemoteName::origin()), None);
}

#[test]
fn a_ref_whose_remainder_is_no_branch_name_names_no_branch() {
    let reference = RefName::try_from("refs/heads/-ledger").expect("a ref");

    assert_eq!(reference.local_branch(), None);
}
