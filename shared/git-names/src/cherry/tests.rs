use super::*;

const UNLANDED: &str = "2222222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn unlanded(subject: &str) -> UnlandedCommit {
    UnlandedCommit {
        commit: Commit::try_from(UNLANDED).expect("a full commit"),
        subject: subject.to_owned(),
    }
}

#[test]
fn a_commit_marked_with_a_plus_is_unlanded() {
    assert_eq!(
        unlanded_commits(&format!("+ {UNLANDED} feat: add the ledger")),
        Ok(vec![unlanded("feat: add the ledger")])
    );
}

#[test]
fn a_commit_marked_with_a_minus_has_an_equivalent_upstream() {
    assert_eq!(
        unlanded_commits("- 1111111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa chore: landed"),
        Ok(Vec::new())
    );
}

#[test]
fn a_branch_git_cherry_says_nothing_about_has_nothing_unlanded() {
    assert_eq!(unlanded_commits(""), Ok(Vec::new()));
}

#[test]
fn an_unlanded_commit_with_an_empty_message_has_an_empty_subject() {
    assert_eq!(
        unlanded_commits(&format!("+ {UNLANDED} ")),
        Ok(vec![unlanded("")])
    );
}

#[test]
fn an_unlanded_commit_with_an_empty_message_reads_the_same_once_its_line_is_trimmed() {
    assert_eq!(
        unlanded_commits(&format!("+ {UNLANDED}")),
        Ok(vec![unlanded("")])
    );
}

#[test]
fn a_marked_line_whose_object_is_not_an_object_name_is_unreadable() {
    assert_eq!(
        unlanded_commits("+ feat: add the ledger"),
        Err(UnreadableCherryLine("+ feat: add the ledger".to_owned()))
    );
}

#[test]
fn a_marked_line_whose_object_is_abbreviated_is_unreadable() {
    assert_eq!(
        unlanded_commits("+ 2222222222 feat: add the ledger"),
        Err(UnreadableCherryLine(
            "+ 2222222222 feat: add the ledger".to_owned()
        ))
    );
}

#[test]
fn a_marked_line_with_nothing_after_the_mark_is_unreadable() {
    assert_eq!(
        unlanded_commits("+ "),
        Err(UnreadableCherryLine("+ ".to_owned()))
    );
}

#[test]
fn an_unmarked_line_is_unreadable() {
    assert_eq!(
        unlanded_commits(&format!("{UNLANDED} feat: add the ledger")),
        Err(UnreadableCherryLine(format!(
            "{UNLANDED} feat: add the ledger"
        )))
    );
}
