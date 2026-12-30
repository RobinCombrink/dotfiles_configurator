//! Own test binary: sets process-wide git environment variables the children it
//! spawns inherit, so no other test may share its process.
use std::ffi::OsStr;
use std::path::Path;

use child_answer::ask_feeding;
use child_answer::git_environment::{credential_command, git_in};

fn the_hook_s_repository(parent: &Path) -> std::path::PathBuf {
    let repository = parent.join("pushing");
    std::fs::create_dir(&repository).expect("a directory for the hook's repository");
    let initialised = git_in(&repository, &["init", "--quiet"]).expect("git is on PATH");
    assert!(initialised.succeeded(), "{}", initialised.complaint());
    let configured = git_in(
        &repository,
        &[
            "config",
            "credential.helper",
            "!f() { echo username=bob; echo password=the-pushing-repository-s-answer; }; f",
        ],
    )
    .expect("git is on PATH");
    assert!(configured.succeeded(), "{}", configured.complaint());
    repository.join(".git")
}

#[test]
fn a_helper_injected_through_configuration_answers_for_a_hook_that_redirects_git() {
    let isolated = tempfile::tempdir().expect("a temporary directory");
    let hook_s_git_directory = the_hook_s_repository(isolated.path());
    let empty_configuration = isolated.path().join("empty.gitconfig");
    std::fs::write(&empty_configuration, "").expect("an empty configuration file");
    let hook_environment: [(&str, &OsStr); 7] = [
        ("GIT_DIR", hook_s_git_directory.as_os_str()),
        ("GIT_CONFIG_NOSYSTEM", OsStr::new("1")),
        ("GIT_CONFIG_GLOBAL", empty_configuration.as_os_str()),
        ("GIT_TERMINAL_PROMPT", OsStr::new("0")),
        ("GIT_CONFIG_COUNT", OsStr::new("1")),
        ("GIT_CONFIG_KEY_0", OsStr::new("credential.helper")),
        (
            "GIT_CONFIG_VALUE_0",
            OsStr::new("!f() { echo username=alice; echo password=the-injected-answer; }; f"),
        ),
    ];
    for (variable, value) in hook_environment {
        // SAFETY: this binary holds no other test, and nothing it started is running yet.
        unsafe { std::env::set_var(variable, value) };
    }
    let mut asking = credential_command();
    asking.arg("fill").current_dir(isolated.path());

    let answered = ask_feeding(&mut asking, b"protocol=https\nhost=example.invalid\n\n")
        .expect("git is on PATH");

    assert!(answered.succeeded(), "{}", answered.complaint());
    let passwords: Vec<&str> = answered
        .said()
        .expect("git speaks text")
        .lines()
        .filter_map(|line| line.strip_prefix("password="))
        .collect();
    assert_eq!(passwords, ["the-injected-answer"]);
}
