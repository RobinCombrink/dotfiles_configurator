use super::*;
use crate::{
    configuration::McpScope,
    machine::{
        Exited,
        workspace_reading::{Fingerprint, MemberReading, ObjectHash},
    },
};
use std::collections::BTreeMap;

fn cargo_said(standard_error: &str) -> CommandOutput {
    CommandOutput {
        exited: Exited::Code(101),
        standard_output: String::new(),
        standard_error: standard_error.to_owned(),
    }
}

fn installing_a_crate() -> DisplacingInvocation {
    installing(
        "claude-session",
        ResolvedCargoSource::Registry { version: None },
    )
}

fn installing(crate_name: &str, source: ResolvedCargoSource) -> DisplacingInvocation {
    DisplacingInvocation::InstallCargoCrate {
        crate_name: CrateName::from(crate_name),
        source,
    }
}

#[test]
fn a_denied_move_is_read_as_the_destination_rather_than_the_file_it_was_built_into() {
    let output = cargo_said(
        "   Replacing C:\\Users\\Alice\\.cargo\\bin\\claude-session.exe\n\
         error: failed to move `C:\\Users\\Alice\\.cargo\\bin\\cargo-installpDjhGc\\claude-session.exe` \
         to `C:\\Users\\Alice\\.cargo\\bin\\claude-session.exe`\n\n\
         Caused by:\n  Access is denied. (os error 5)\n",
    );

    assert_eq!(
        installing_a_crate().refused_destination(&output),
        Some(PathBuf::from(
            "C:\\Users\\Alice\\.cargo\\bin\\claude-session.exe"
        ))
    );
}

#[test]
fn a_denied_move_whose_paths_wrapped_across_lines_still_names_its_destination() {
    let output = cargo_said(
        "error: failed to move `C:\\temp\\claude-session.exe`\n       \
         to `C:\\Users\\Alice\\.cargo\\bin\\claude-session.exe`\n",
    );

    assert_eq!(
        installing_a_crate().refused_destination(&output),
        Some(PathBuf::from(
            "C:\\Users\\Alice\\.cargo\\bin\\claude-session.exe"
        ))
    );
}

#[test]
fn a_failure_that_names_no_path_it_could_not_write_is_not_recovered_from_by_displacing() {
    let output = cargo_said("error: could not compile `claude-session` (bin \"claude-session\")");

    assert_eq!(installing_a_crate().refused_destination(&output), None);
}

fn build_cache() -> PathBuf {
    PathBuf::from("C:\\Users\\Alice\\.dotfiles_configurator\\build-cache")
}

fn clone_directory() -> PathBuf {
    PathBuf::from("C:/Repositories/Alice/dotfiles")
}

fn workspace_source() -> WorkspaceSource {
    WorkspaceSource::of(
        clone_directory(),
        Revision::from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c"),
    )
    .expect("a clone directory with a name")
}

fn installing_the_member(crate_name: &str) -> MemberInstall {
    MemberInstall {
        source: workspace_source(),
        crate_name: CrateName::from(crate_name),
        directory: PathBuf::from("tools/a-directory-of-another-name"),
    }
}

fn value_of<'environment>(
    environment: &'environment [(String, String)],
    name: &str,
) -> Option<&'environment str> {
    environment
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn installing_a_crate_has_cargo_fetch_git_repositories_through_the_git_command_line() {
    assert_eq!(
        value_of(
            &installing_a_crate().command_line().environment,
            "CARGO_NET_GIT_FETCH_WITH_CLI"
        ),
        Some("true")
    );
}

#[test]
fn a_workspace_has_cargo_fetch_git_repositories_through_the_git_command_line() {
    assert_eq!(
        value_of(
            &workspace_source().environment(&build_cache()),
            "CARGO_NET_GIT_FETCH_WITH_CLI"
        ),
        Some("true")
    );
}

#[test]
fn a_crate_from_the_registry_is_left_to_build_where_cargo_would_put_it() {
    let invocation = installing("ripgrep", ResolvedCargoSource::Registry { version: None });

    assert_eq!(
        value_of(&invocation.command_line().environment, "CARGO_TARGET_DIR"),
        None
    );
}

#[test]
fn a_crate_from_a_path_is_left_to_build_where_cargo_would_put_it() {
    let invocation = installing(
        "stop-gate",
        ResolvedCargoSource::Path {
            path: PathBuf::from("C:\\Repositories\\dotfiles\\tools\\stop-gate"),
        },
    );

    assert_eq!(
        value_of(&invocation.command_line().environment, "CARGO_TARGET_DIR"),
        None
    );
}

#[test]
fn a_crate_from_the_registry_is_installed_by_name_with_the_lockfile_it_publishes() {
    assert_eq!(
        installing("ripgrep", ResolvedCargoSource::Registry { version: None })
            .command_line()
            .arguments,
        vec!["install", "--locked", "--force", "ripgrep"]
    );
}

#[test]
fn a_crate_pinned_to_a_version_is_installed_at_exactly_that_version() {
    let arguments = installing(
        "cargo-mutants",
        ResolvedCargoSource::Registry {
            version: Some(CrateVersion::try_from("27.1.0").unwrap()),
        },
    )
    .command_line()
    .arguments;

    assert_eq!(
        arguments,
        vec![
            "install",
            "--locked",
            "--force",
            "--version",
            "27.1.0",
            "cargo-mutants"
        ]
    );
}

#[test]
fn a_crate_from_a_directory_is_installed_by_that_directory_rather_than_by_name() {
    let arguments = installing(
        "stop-gate",
        ResolvedCargoSource::Path {
            path: PathBuf::from("C:\\Repositories\\dotfiles\\tools\\stop-gate"),
        },
    )
    .command_line()
    .arguments;

    assert_eq!(
        arguments,
        vec![
            "install",
            "--locked",
            "--force",
            "--path",
            "C:\\Repositories\\dotfiles\\tools\\stop-gate",
        ]
    );
}

#[test]
fn a_workspace_member_is_built_untracked_from_its_own_directory_of_the_workspaces_worktree() {
    let install = installing_the_member("stop-gate");

    assert_eq!(
        install.command_line(&build_cache()).arguments,
        vec![
            "install".to_owned(),
            "--locked".to_owned(),
            "--no-track".to_owned(),
            "--root".to_owned(),
            install
                .staging_directory(&build_cache())
                .display()
                .to_string(),
            "--path".to_owned(),
            workspace_source()
                .directory(&build_cache())
                .join("tools/a-directory-of-another-name")
                .display()
                .to_string(),
        ]
    );
}

#[test]
fn a_workspace_member_stages_inside_the_build_cache_rather_than_where_cargo_installs() {
    let staging = installing_the_member("stop-gate").staging_directory(&build_cache());

    assert!(staging.starts_with(build_cache()), "{}", staging.display());
}

#[test]
fn two_members_of_one_workspace_never_stage_in_the_same_directory() {
    assert_ne!(
        installing_the_member("stop-gate").staging_directory(&build_cache()),
        installing_the_member("sweep").staging_directory(&build_cache())
    );
}

fn workspace_at(revision: &str, members: &[&str]) -> WorkspaceReading {
    WorkspaceReading {
        revision: Revision::from(revision),
        members: members
            .iter()
            .map(|name| {
                let fingerprint = Fingerprint {
                    crate_subtree: ObjectHash::from("aaa"),
                    workspace_bindings: BTreeMap::new(),
                    lock_closure: ObjectHash::from("ccc"),
                    dependency_subtrees: BTreeMap::new(),
                };
                (
                    CrateName::from(*name),
                    MemberReading {
                        directory: Path::new("tools").join(name),
                        desired: fingerprint,
                        binaries: BTreeSet::new(),
                    },
                )
            })
            .collect(),
    }
}

fn changed(members: &[&str]) -> Vec<CrateName> {
    members.iter().map(|name| CrateName::from(*name)).collect()
}

#[test]
fn a_workspace_build_names_each_changed_member_and_keeps_going_past_one_that_fails() {
    let reading = workspace_at(
        "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c",
        &["stop-gate", "live-set", "session-mining"],
    );

    let build = WorkspaceBuild::of(
        clone_directory(),
        &reading,
        changed(&["stop-gate", "live-set"]),
    )
    .expect("two members to build");

    assert_eq!(
        build.command_line(&build_cache()).arguments,
        vec![
            "build",
            "--release",
            "--locked",
            "--keep-going",
            "--message-format=json-render-diagnostics",
            "-p",
            "live-set",
            "-p",
            "stop-gate",
        ]
    );
}

#[test]
fn a_workspace_with_no_member_to_change_has_nothing_to_build() {
    let reading = workspace_at("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c", &["stop-gate"]);

    assert_eq!(
        WorkspaceBuild::of(clone_directory(), &reading, changed(&[])),
        None
    );
}

#[test]
fn every_revision_of_a_workspace_is_built_in_the_directory_its_repository_names() {
    let target_directories = [
        "1b9e0c1d2f3a4b5c6d7e8f90a1b2c3d4e5f60718",
        "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c",
    ]
    .map(|revision| {
        let source = WorkspaceSource::of(clone_directory(), Revision::from(revision))
            .expect("a clone directory with a name");
        value_of(&source.environment(&build_cache()), "CARGO_TARGET_DIR").map(PathBuf::from)
    });

    let named_by_the_repository = Some(build_cache().join("dotfiles"));
    assert_eq!(
        target_directories,
        [named_by_the_repository.clone(), named_by_the_repository]
    );
}

#[test]
fn a_workspace_build_checks_its_revision_out_beside_rather_than_inside_its_build_directory() {
    let source = workspace_source();

    let worktree = source.directory(&build_cache());

    assert!(!worktree.starts_with(source.build_directory(&build_cache())));
}

fn registering(server: ClaudeMcpServer) -> ReplacingInvocation {
    ReplacingInvocation::ClaudeMcpServer {
        server: Box::new(server),
    }
}

fn serena() -> ClaudeMcpServer {
    let mut environment = BTreeMap::new();
    environment.insert("SERENA_HOME".to_owned(), "C:\\dotfiles\\serena".to_owned());

    ClaudeMcpServer {
        name: McpServerName::from("serena"),
        scope: McpScope::User,
        command: "serena".to_owned(),
        args: vec!["start-mcp-server".to_owned()],
        environment,
    }
}

#[test]
fn registering_a_server_passes_its_environment_before_the_command() {
    assert_eq!(
        registering(serena()).commands().claim_the_name.arguments,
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
        registering(serena()).commands().free_the_name.arguments,
        vec!["mcp", "remove", "--scope", "user", "serena"]
    );
}

#[test]
fn a_refused_claim_on_a_name_something_was_removed_from_leaves_that_name_holding_nothing() {
    let outcome = registering(serena())
        .refused_claim(true, anyhow::anyhow!("claude refused"))
        .expect("a half-applied replacement is an outcome rather than an error");

    match outcome {
        Replacement::RemovedButCouldNotAdd { name, .. } => {
            assert_eq!(name, McpServerName::from("serena"));
        }
        Replacement::Replaced => panic!("a refused claim did not replace anything"),
    }
}

#[test]
fn a_refused_claim_on_a_name_nothing_was_removed_from_took_nothing_away_to_report() {
    let error = registering(serena())
        .refused_claim(false, anyhow::anyhow!("claude refused"))
        .expect_err("a refusal that changed nothing is an error");

    assert_eq!(error.to_string(), "claude refused");
}

#[test]
fn the_tools_uv_reports_as_behind_are_asked_for_even_where_uv_is_set_to_work_offline() {
    assert!(
        ReadInvocation::UvOutdatedTools
            .arguments()
            .contains(&"--no-offline".to_owned())
    );
}

#[test]
fn a_record_is_untracked_whole_by_the_specification_that_tells_it_apart() {
    let untracking = RecordUntracking {
        specification: "git+https://Alice@github.com/Alice/dotfiles?rev=0c532c68bd883d1e6b002ad5bb1f40aa2ed70f66#session-mining@0.1.0".to_owned(),
        binary_files: vec!["session-census.exe".to_owned()],
    };

    assert_eq!(
        untracking.command_line().arguments,
        vec![
            "uninstall",
            "git+https://Alice@github.com/Alice/dotfiles?rev=0c532c68bd883d1e6b002ad5bb1f40aa2ed70f66#session-mining@0.1.0",
        ]
    );
}

#[test]
fn fvm_is_asked_for_its_answers_in_the_form_a_program_reads() {
    let asked = |invocation: ReadInvocation| {
        format!("{} {}", invocation.tool(), invocation.arguments().join(" "))
    };

    assert_eq!(
        asked(ReadInvocation::FvmNewestStableRelease),
        "fvm api releases --compress --limit 1 --filter-channel stable"
    );
    assert_eq!(
        asked(ReadInvocation::FvmInstalledVersions),
        "fvm api list --compress --skip-size-calculation"
    );
    assert_eq!(
        asked(ReadInvocation::FvmContext),
        "fvm api context --compress"
    );
}
