use super::*;
use std::collections::BTreeMap;
use {
    crate::machine::Exited,
    configuration::{McpScope, McpServerName},
};

fn claude_said(code: i32, standard_error: &str) -> CommandOutput {
    CommandOutput {
        exited: Exited::Code(code),
        standard_output: String::new(),
        standard_error: standard_error.to_owned(),
    }
}

#[test]
fn a_removal_claude_carried_out_took_a_server_away() {
    assert_eq!(Removal::read(&claude_said(0, "")), Some(Removal::Removed));
}

#[test]
fn a_removal_of_a_name_the_scope_does_not_hold_took_nothing_away() {
    let refusal = "No MCP server named \"serena\" in user scope\n";

    assert_eq!(
        Removal::read(&claude_said(1, refusal)),
        Some(Removal::NothingHeld)
    );
}

#[test]
fn a_removal_refused_for_any_other_reason_says_nothing_of_what_claude_holds() {
    assert_eq!(
        Removal::read(&claude_said(1, "Invalid scope: everywhere\n")),
        None
    );
}

fn serena() -> ClaudeMcpServer {
    let mut environment = BTreeMap::new();
    environment.insert("SERENA_HOME".to_owned(), "C:\\dotfiles\\serena".to_owned());

    ClaudeMcpServer {
        name: McpServerName::from("serena"),
        scope: McpScope::User,
        command: "serena".to_owned(),
        arguments: vec!["start-mcp-server".to_owned()],
        environment,
    }
}

#[test]
fn registering_a_server_passes_its_environment_before_the_command() {
    assert_eq!(
        adding(&serena()).arguments,
        vec![
            "mcp",
            "add",
            "--scope",
            "user",
            "serena",
            "--env",
            "SERENA_HOME=C:\\dotfiles\\serena",
            "--",
            "serena",
            "start-mcp-server",
        ]
    );
}

#[test]
fn registering_a_server_frees_its_name_in_the_scope_the_new_registration_claims() {
    assert_eq!(
        removing(&serena()).arguments,
        vec!["mcp", "remove", "--scope", "user", "serena"]
    );
}
