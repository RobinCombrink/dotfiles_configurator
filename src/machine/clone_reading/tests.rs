use super::*;

fn stable() -> GitReferenceName {
    GitReferenceName::from("stable")
}

fn commit(digit: char) -> GitCommit {
    GitCommit::try_from(digit.to_string().repeat(40).as_str()).expect("40 hexadecimal digits")
}

#[test]
fn a_clone_on_another_branch_has_drifted_naming_the_branch_it_is_on() {
    let main = CheckedOut::Branch(GitReferenceName::from("main"));
    let reading = HeadReading {
        checked_out: main.clone(),
        commit: commit('a'),
        tip: OriginTip::Held,
    };

    assert_eq!(
        reading.drift_from(&stable()),
        Some(BranchDrift::NotCheckedOut {
            declared: stable(),
            checked_out: main,
        })
    );
}

#[test]
fn a_clone_with_no_branch_checked_out_has_drifted_even_at_the_tip() {
    let reading = HeadReading {
        checked_out: CheckedOut::NoBranch,
        commit: commit('a'),
        tip: OriginTip::Held,
    };

    assert_eq!(
        reading.drift_from(&stable()),
        Some(BranchDrift::NotCheckedOut {
            declared: stable(),
            checked_out: CheckedOut::NoBranch,
        })
    );
}

#[test]
fn a_clone_without_the_tip_of_its_branch_has_drifted_naming_both_commits() {
    let reading = HeadReading {
        checked_out: CheckedOut::Branch(stable()),
        commit: commit('a'),
        tip: OriginTip::Missing(commit('b')),
    };

    assert_eq!(
        reading.drift_from(&stable()),
        Some(BranchDrift::WithoutTheTip {
            branch: stable(),
            commit: commit('a'),
            tip: commit('b'),
        })
    );
}

#[test]
fn a_clone_on_its_branch_holding_the_tip_has_not_drifted() {
    let reading = HeadReading {
        checked_out: CheckedOut::Branch(stable()),
        commit: commit('a'),
        tip: OriginTip::Held,
    };

    assert_eq!(reading.drift_from(&stable()), None);
}
