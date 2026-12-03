use super::*;

#[test]
fn a_checkouts_worktrees_sit_in_the_agent_directory_inside_that_checkout() {
    assert_eq!(
        worktrees_within_a_checkout(),
        PathBuf::from_iter([".claude", "worktrees"])
    );
}

fn alices_home() -> ClaudeHome {
    ClaudeHome::beneath(Path::new("alice-home"))
}

fn every_named_child(home: &ClaudeHome) -> Vec<PathBuf> {
    vec![
        home.live_set(),
        home.sessions(),
        home.projects(),
        home.watermarks(),
        home.skills(),
        home.dotfiles_plugin(),
        home.settings(),
        home.roster(),
        home.sweep_lock(),
        home.installed_plugins(),
        home.decision_lines(),
        home.check_firings_log(),
        home.github_writes_log(),
        home.linear_writes_log(),
        home.sub_agent_start_marks(),
        home.doctrine_shown(),
        home.issue_keys_cache(),
        home.simplification_passes(),
        home.type_audits(),
    ]
}

#[test]
fn the_machine_state_root_is_the_agent_directory_inside_the_home_it_was_derived_from() {
    assert_eq!(
        alices_home().root(),
        Path::new("alice-home").join(".claude")
    );
}

#[test]
fn cargo_keeps_its_home_beside_the_machine_state_root_rather_than_inside_it() {
    assert_eq!(
        alices_home().cargo_home(),
        Path::new("alice-home").join(".cargo")
    );
}

#[test]
fn the_home_a_root_was_derived_from_stays_reachable_for_expanding_a_tilde() {
    assert_eq!(alices_home().user_directory(), Path::new("alice-home"));
}

#[test]
fn every_named_child_sits_beneath_the_machine_state_root() {
    let home = alices_home();
    for child in every_named_child(&home) {
        assert!(
            child.starts_with(home.root()),
            "{} escapes {}",
            child.display(),
            home.root().display()
        );
    }
}

#[test]
fn no_two_named_children_resolve_to_the_same_path() {
    let home = alices_home();
    let children = every_named_child(&home);
    let distinct: std::collections::BTreeSet<_> = children.iter().collect();
    assert_eq!(distinct.len(), children.len());
}

#[test]
fn the_decision_lines_the_receiver_imports_are_a_file_inside_the_telemetry_directory() {
    assert_eq!(
        alices_home().decision_lines(),
        PathBuf::from_iter(["alice-home", ".claude", "telemetry", "tool-decisions.jsonl"])
    );
}

#[test]
fn the_check_firing_log_is_a_file_inside_the_telemetry_directory() {
    assert_eq!(
        alices_home().check_firings_log(),
        PathBuf::from_iter(["alice-home", ".claude", "telemetry", "check-firings.jsonl"])
    );
}

#[test]
fn the_github_write_log_is_a_file_inside_the_telemetry_directory() {
    assert_eq!(
        alices_home().github_writes_log(),
        PathBuf::from_iter(["alice-home", ".claude", "telemetry", "github-writes.jsonl"])
    );
}

#[test]
fn the_linear_write_log_is_a_file_inside_the_telemetry_directory_beside_the_github_one() {
    assert_eq!(
        alices_home().linear_writes_log(),
        PathBuf::from_iter(["alice-home", ".claude", "telemetry", "linear-writes.jsonl"])
    );
}

#[test]
fn the_settings_read_are_the_ones_claude_code_exports_from() {
    assert_eq!(
        alices_home().settings(),
        PathBuf::from_iter(["alice-home", ".claude", "settings.json"])
    );
}

#[test]
fn the_installed_dotfiles_plugin_is_the_directory_of_that_name_among_the_skills() {
    assert_eq!(
        alices_home().dotfiles_plugin(),
        PathBuf::from_iter(["alice-home", ".claude", "skills", "dotfiles"])
    );
}

#[test]
fn the_installed_plugin_record_is_a_file_inside_the_plugins_directory() {
    assert_eq!(
        alices_home().installed_plugins(),
        PathBuf::from_iter(["alice-home", ".claude", "plugins", "installed_plugins.json"])
    );
}

#[test]
fn the_sub_agent_start_marks_directory_sits_directly_beneath_the_root() {
    assert_eq!(
        alices_home().sub_agent_start_marks(),
        PathBuf::from_iter(["alice-home", ".claude", "sub-agent-start-marks"])
    );
}

#[test]
fn the_doctrine_shown_directory_sits_directly_beneath_the_root() {
    assert_eq!(
        alices_home().doctrine_shown(),
        PathBuf::from_iter(["alice-home", ".claude", "doctrine-shown"])
    );
}

#[test]
fn the_type_audits_directory_sits_directly_beneath_the_root_beside_the_simplification_passes() {
    assert_eq!(
        (
            alices_home().type_audits(),
            alices_home().simplification_passes()
        ),
        (
            PathBuf::from_iter(["alice-home", ".claude", "type-audits"]),
            PathBuf::from_iter(["alice-home", ".claude", "simplification-passes"])
        )
    );
}

#[test]
fn a_machine_reporting_no_home_is_read_as_something_not_found_rather_than_as_a_fault() {
    assert_eq!(io::Error::from(NoHome).kind(), io::ErrorKind::NotFound);
}
