use super::*;

fn candidates(paths: &[&str]) -> Candidates {
    Candidates::try_from(paths.iter().map(PathBuf::from).collect::<Vec<_>>())
        .expect("at least one candidate")
}

#[test]
fn a_check_reads_as_what_was_not_true_rather_than_as_the_condition_it_tests() {
    let check = PresenceCheck::CommandOnPath {
        command: "git".to_owned(),
    };

    assert_eq!(check.to_string(), "git is not on the path");
}

#[test]
fn a_path_check_with_no_candidates_cannot_be_made() {
    assert!(Candidates::try_from(Vec::new()).is_err());
}

#[test]
fn a_path_check_declaring_no_candidates_is_not_read() {
    let read = serde_json::from_str::<PresenceCheck>(r#"{ "check": "path_exists", "paths": [] }"#);

    assert!(read.is_err());
}

#[test]
fn a_path_check_no_candidate_answered_names_every_candidate() {
    let check = PresenceCheck::PathExists {
        paths: candidates(&["C:/Program Files/Docker", "AppData/Local/Docker"]),
    };

    assert_eq!(
        check.to_string(),
        "none of C:/Program Files/Docker, AppData/Local/Docker exists"
    );
}

#[test]
fn an_answered_path_check_names_the_candidate_that_answered_and_every_one_that_did_not() {
    let check = PresenceCheck::PathExists {
        paths: candidates(&[
            "C:/Program Files/Docker",
            "AppData/Local/Docker",
            "D:/Docker",
        ]),
    };

    assert_eq!(
        check.answered(&Answer::Candidate(PathBuf::from("AppData/Local/Docker"))),
        Some(AnsweringCandidate {
            answering: PathBuf::from("AppData/Local/Docker"),
            unanswered: vec![
                PathBuf::from("C:/Program Files/Docker"),
                PathBuf::from("D:/Docker"),
            ],
        })
    );
}

fn answer_where(
    check: &PresenceCheck,
    found: &str,
    printed: Result<&str, &'static str>,
) -> Result<Option<Answer>, &'static str> {
    check.answer(
        |candidate| candidate == Path::new(found),
        |program| program == found,
        |_| printed.map(str::to_owned),
    )
}

#[test]
fn a_path_check_is_answered_by_the_first_candidate_that_exists() {
    let check = PresenceCheck::PathExists {
        paths: candidates(&["C:/Program Files/Docker", "D:/Docker"]),
    };

    assert_eq!(
        ["D:/Docker", "E:/Docker"].map(|found| answer_where(&check, found, Err("not asked"))),
        [
            Ok(Some(Answer::Candidate(PathBuf::from("D:/Docker")))),
            Ok(None)
        ]
    );
}

#[test]
fn a_program_check_is_answered_only_where_that_program_is_on_the_path() {
    let check = PresenceCheck::CommandOnPath {
        command: "git".to_owned(),
    };

    assert_eq!(
        ["git", "gh"].map(|found| answer_where(&check, found, Err("not asked"))),
        [Ok(Some(Answer::TheCheckItself)), Ok(None)]
    );
}

#[test]
fn an_output_check_whose_command_cannot_be_run_is_neither_answered_nor_unanswered() {
    let check = PresenceCheck::CommandOutputContains {
        shell: Shell::Bash,
        arguments: vec!["completions".to_owned()],
        contains: "ready".to_owned(),
    };

    assert_eq!(
        answer_where(&check, "bash", Err("bash did not start")),
        Err("bash did not start")
    );
}

#[test]
fn a_check_answering_with_itself_names_no_candidate() {
    let check = PresenceCheck::CommandOnPath {
        command: "git".to_owned(),
    };

    assert_eq!(check.answered(&Answer::TheCheckItself), None);
}
