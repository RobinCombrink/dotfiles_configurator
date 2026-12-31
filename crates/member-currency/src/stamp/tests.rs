use super::*;

const A_COMMIT: &str = "e54928664eb4222b2ea79c7ef56126c5c58c7e01";

fn stamp_printed(output: &str) -> Stamp<String> {
    asked(Ok(output))
}

fn asked(outcome: Result<&str, String>) -> Stamp<String> {
    let stop_gate = BinaryName::try_from("stop-gate").expect("a binary name");
    Stamp::reported_by(&stop_gate, outcome)
}

fn naming_no_commit(printed: &str) -> Stamp<String> {
    Stamp::Unreadable(UnreadableStamp::NamesNoCommit {
        printed: printed.to_owned(),
    })
}

#[test]
fn a_binary_naming_itself_and_a_commit_reports_that_commit() {
    assert_eq!(
        stamp_printed(&format!("stop-gate {A_COMMIT}\n")),
        Stamp::Commit(Commit::try_from(A_COMMIT).expect("a full commit"))
    );
}

#[test]
fn a_binary_built_under_no_repository_reports_an_unrecorded_build() {
    assert_eq!(stamp_printed("stop-gate unrecorded\n"), Stamp::Unrecorded);
}

#[test]
fn a_binary_built_before_the_stamp_reporting_its_package_version_is_unreadable() {
    assert_eq!(
        stamp_printed("stop-gate 0.1.0\n"),
        naming_no_commit("stop-gate 0.1.0")
    );
}

#[test]
fn a_binary_reporting_another_name_is_unreadable_even_beside_a_commit() {
    let printed = format!("ci-checks {A_COMMIT}");

    assert_eq!(stamp_printed(&printed), naming_no_commit(&printed));
}

#[test]
fn a_commit_spelled_in_capitals_is_not_one_the_stamp_writes() {
    let printed = format!("stop-gate {}", A_COMMIT.to_uppercase());

    assert_eq!(stamp_printed(&printed), naming_no_commit(&printed));
}

#[test]
fn an_abbreviated_commit_is_told_as_no_commit() {
    let Stamp::Unreadable(unreadable) = stamp_printed("stop-gate e54928664\n") else {
        panic!("nine characters are not a commit");
    };

    assert_eq!(
        unreadable.to_string(),
        "it reports \"stop-gate e54928664\" rather than its name and the commit it was built from"
    );
}

#[test]
fn a_binary_that_could_not_be_asked_holds_what_the_caller_was_told() {
    let refused = "exited with 2".to_owned();

    assert_eq!(
        asked(Err(refused.clone())),
        Stamp::Unreadable(UnreadableStamp::RunFailed(refused))
    );
}
