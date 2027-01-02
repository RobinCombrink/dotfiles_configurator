use {
    crate::{
        declarations::{
            A_NEWER_CONFIGURATOR, GITCONFIG_LINK, RIPGREP, Reporting, SERENA, SHFMT,
            application_checked_by, building_the_dotfiles_workspace, cargo_package,
            checkout_around, clone_directory_of, coderabbit_findings, crate_version,
            declared_application, declaring, document_for_every_machine, dotfiles_repository,
            dotnet_tool, dotnet_tool_at, dotnet_version, environment_variable,
            hold_a_binary_an_earlier_build_left, hold_the_workspace, links_converged_in,
            loaded_for_a_personal_machine, machine_running_what_dart_installs,
            machine_with_stop_gate_installed, machine_with_the_workspace_cloned, named_repository,
            neovim, on_a_runtime, package, plan, planned, publish_release, publish_serena_at_1_7_0,
            read_out_of_a_checkout, released_binary, repository, search_path_entry_under_home,
            shfmt_behind_what_winget_offers, source_named_in, symlink_from_the_dotfiles_repository,
            uv_tool, uv_tool_at, variable_named, winget_package, winget_package_at,
            write_configurations,
        },
        fake_machine::{
            CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED, FakeMachine,
            dotfiles_repository_path, filesystem_root,
        },
    },
    configuration::{
        Application, BinaryName, Candidates, CloneDepth, Command, DeclaredNotice, Notice, Package,
        PresenceCheck, RepositoryClone, Requirement, Resource, Shell, Tool, UnreportedVersion,
        UvToolName, UvToolVersion, VariableValue, Version, WingetPackageId, WingetVersion,
    },
    dotfiles_configurator::{
        convergence::{
            ChangeSet, DriftReason, Finding, Impediment, UnreadableReason, VersionDrift,
            source_reading::ReadFailure,
        },
        currency::own_currency,
        desired_state::{ChangeSetResource, Resolved},
        machine::{
            CommandOutput, Exited, FailedExit, ReadInvocation, ReadMachine,
            dart_reading::{DartReadFailure, DartReading},
            environment_reading::SetVariable,
        },
        reporting::RunKind,
    },
    proptest::prelude::*,
    reqwest::StatusCode,
    std::{
        fs,
        num::NonZeroU32,
        path::{Path, PathBuf},
    },
};

async fn planned_declaring(resources: Vec<Resource>, machine: &FakeMachine) -> ChangeSet {
    planned(&declaring(resources, Vec::new()), machine).await
}

#[track_caller]
fn assert_converged(change_set: &ChangeSet) {
    assert!(change_set.changes.is_empty(), "{change_set}");
    assert!(change_set.is_converged(), "{change_set}");
}

#[track_caller]
fn only_drift(change_set: &ChangeSet) -> &DriftReason {
    let [change] = change_set.changes.as_slice() else {
        panic!("expected one change:\n{change_set}");
    };
    assert!(change_set.blocked.is_empty(), "{change_set}");
    &change.reason
}

#[track_caller]
fn only_impediment(change_set: &ChangeSet) -> &Impediment {
    let [blocked] = change_set.blocked.as_slice() else {
        panic!("expected one blocked resource:\n{change_set}");
    };
    assert!(change_set.changes.is_empty(), "{change_set}");
    assert!(!change_set.is_converged(), "{change_set}");
    &blocked.impediment
}

#[tokio::test]
async fn a_declared_application_that_is_not_installed_is_reported_as_a_change() {
    let change_set = planned_declaring(
        vec![declared_application("Neovim")],
        &FakeMachine::default(),
    )
    .await;

    let reason = only_drift(&change_set);
    assert!(
        matches!(reason, DriftReason::NotInstalled { .. }),
        "{reason:?}"
    );
}

#[tokio::test]
async fn a_declared_application_that_is_already_installed_is_reported_as_converged() {
    let machine = FakeMachine::default();
    machine.install_application(&neovim());

    let change_set = planned_declaring(vec![declared_application("Neovim")], &machine).await;

    assert_converged(&change_set);
    assert!(
        change_set.converged.iter().any(|resource| matches!(
            resource,
            ChangeSetResource::Declared(resolved)
                if *resolved.declared() == declared_application("Neovim")
        )),
        "{change_set}"
    );
}

fn checked_by_any_of(paths: &[&str]) -> PresenceCheck {
    PresenceCheck::PathExists {
        paths: Candidates::try_from(paths.iter().map(PathBuf::from).collect::<Vec<_>>())
            .expect("at least one candidate"),
    }
}

#[tokio::test]
async fn an_application_checked_by_a_path_is_reported_as_converged_once_that_path_is_there() {
    let machine = FakeMachine::default();
    machine.add_own_file(machine.home_directory().join(".local/share/nvim"));
    let declared = application_checked_by("Neovim", checked_by_any_of(&[".local/share/nvim"]));

    let change_set = planned_declaring(vec![Resource::Application(declared)], &machine).await;

    assert_converged(&change_set);
}

const DOCKER_PATHS: [&str; 2] = ["Programs/Docker", "AppData/Docker"];

#[tokio::test]
async fn an_application_found_at_either_of_its_paths_is_converged_naming_the_one_that_answered() {
    for found in DOCKER_PATHS {
        let machine = FakeMachine::default();
        machine.add_own_file(machine.home_directory().join(found));
        let declared = application_checked_by("Docker", checked_by_any_of(&DOCKER_PATHS));

        let change_set = planned_declaring(vec![Resource::Application(declared)], &machine).await;

        assert_converged(&change_set);
        let [finding] = change_set.found.as_slice() else {
            panic!("{change_set}");
        };
        let Finding::AnsweredBy(answer) = &finding.finding else {
            panic!("{finding:?}");
        };
        assert_eq!(answer.answering, Path::new(found));
    }
}

#[tokio::test]
async fn an_application_at_none_of_its_paths_is_reported_as_a_change_naming_every_one() {
    let declared = application_checked_by("Docker", checked_by_any_of(&DOCKER_PATHS));

    let change_set = planned_declaring(
        vec![Resource::Application(declared)],
        &FakeMachine::default(),
    )
    .await;

    let DriftReason::NotInstalled { presence_check } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(*presence_check, checked_by_any_of(&DOCKER_PATHS));
}

#[tokio::test]
async fn an_application_whose_presence_check_cannot_be_run_is_blocked_rather_than_drifted() {
    let machine = FakeMachine::default();
    machine.make_check_fail_to_run(Shell::Bash, asking_after_completions());
    let declared = application_checked_by("Neovim", completions_are_ready(Shell::Bash));

    let change_set = planned_declaring(vec![Resource::Application(declared)], &machine).await;

    assert!(matches!(
        only_impediment(&change_set),
        Impediment::ActualStateUnreadable(_)
    ));
}

#[tokio::test]
async fn a_shallow_clone_of_a_repository_declaring_no_depth_is_reported_as_a_change() {
    let machine = FakeMachine::default();
    machine.hold_shallow_clone(
        &clone_directory_of("Alice/notes"),
        CloneDepth::from(NonZeroU32::MIN),
    );

    let change_set = planned_declaring(vec![repository("Alice/notes")], &machine).await;

    let DriftReason::ShallowClone { clone_directory } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(*clone_directory, clone_directory_of("Alice/notes"));
}

#[tokio::test]
async fn a_shallow_clone_of_a_repository_declaring_a_depth_is_reported_as_converged() {
    let machine = FakeMachine::default();
    let one_commit = CloneDepth::from(NonZeroU32::MIN);
    machine.hold_shallow_clone(&clone_directory_of("flutter/flutter"), one_commit);
    let declared = Resource::Repository(RepositoryClone {
        repository: named_repository("flutter/flutter"),
        depth: Some(one_commit),
    });

    let change_set = planned_declaring(vec![declared], &machine).await;

    assert_converged(&change_set);
}

fn machine_reporting_ripgrep_as(printed: &str) -> FakeMachine {
    let machine = FakeMachine::default();
    publish_release(&machine, RIPGREP, "v15.1.0");
    machine.hold_binary(
        machine.binaries_directory().join("rg.exe"),
        printed.to_owned(),
    );
    machine
}

fn version(version: &str) -> Version {
    Version::try_from(version).expect("a version")
}

#[tokio::test]
async fn a_released_binary_the_machine_does_not_have_is_reported_as_a_change() {
    let machine = FakeMachine::default();
    publish_release(&machine, RIPGREP, "v15.1.0");

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    let DriftReason::ReleaseNotInstalled { released, .. } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(*released, version("15.1.0"));
}

#[tokio::test]
async fn a_released_binary_at_the_version_of_the_latest_release_is_reported_as_converged() {
    let machine = machine_reporting_ripgrep_as("ripgrep 15.1.0");

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_released_binary_behind_the_latest_release_is_a_change_naming_both_versions() {
    let machine = machine_reporting_ripgrep_as("ripgrep 14.0.0");

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    let DriftReason::BehindRelease {
        installed,
        released,
        ..
    } = only_drift(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(
        (installed, released),
        (&version("14.0.0"), &version("15.1.0"))
    );
}

#[tokio::test]
async fn a_binary_printing_its_version_somewhere_else_than_declared_is_refused_not_misread() {
    let machine = machine_reporting_ripgrep_as("ripgrep version 15.1.0");

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    let Impediment::ActualStateUnreadable(UnreadableReason::VersionUnreported(
        UnreportedVersion::NotAVersion { printed, .. },
    )) = only_impediment(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(printed, "version");
}

#[tokio::test]
async fn a_released_binary_that_refuses_the_version_request_is_blocked_in_its_own_words() {
    let machine = machine_reporting_ripgrep_as("");
    machine.refuse_the_version_of(
        machine.binaries_directory().join("rg.exe"),
        "error: unexpected argument".to_owned(),
    );

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    let Impediment::ActualStateUnreadable(UnreadableReason::VersionRequestFailed {
        failure, ..
    }) = only_impediment(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(
        *failure,
        FailedExit {
            exited: Exited::Code(2),
            standard_error: "error: unexpected argument".to_owned(),
        }
    );
}

#[tokio::test]
async fn a_released_binary_printing_its_version_as_a_key_and_a_value_is_read_as_the_value() {
    let machine = machine_reporting_ripgrep_as("ripgrep version=15.1.0,");

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_released_binary_from_a_repository_that_has_published_nothing_is_blocked_rather_than_a_change()
 {
    let change_set = planned_declaring(
        vec![released_binary("rg.exe", RIPGREP)],
        &FakeMachine::default(),
    )
    .await;

    let Impediment::ActualStateUnreadable(UnreadableReason::NoRelease { repository }) =
        only_impediment(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(*repository, named_repository(RIPGREP));
}

#[tokio::test]
async fn a_released_binary_whose_repository_cannot_be_asked_is_blocked_rather_than_a_change() {
    let machine = FakeMachine::default();
    machine.make_release_reading_fail(named_repository(RIPGREP));

    let change_set = planned_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(
            impediment,
            Impediment::ActualStateUnreadable(UnreadableReason::ReadFailed(_))
        ),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_build_behind_its_own_latest_release_is_a_change_no_configuration_declared() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);

    let change_set = planned_declaring(Vec::new(), &machine).await;

    let DriftReason::BehindRelease {
        installed,
        released,
        ..
    } = only_drift(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(
        (installed, released),
        (
            &version(CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED),
            &version(A_NEWER_CONFIGURATOR)
        )
    );
    assert_eq!(
        change_set.changes[0].resource,
        ChangeSetResource::Declared(Resolved::of_the_run(Resource::Application(
            Application::ReleasedBinary(own_currency())
        )))
    );
}

#[tokio::test]
async fn a_build_at_its_own_latest_release_is_reported_as_converged() {
    let change_set = planned_declaring(Vec::new(), &FakeMachine::default()).await;

    assert_converged(&change_set);
}

const POWERSHELL: &str = "Microsoft.PowerShell";

fn winget_id(id: &str) -> WingetPackageId {
    id.into()
}

#[tokio::test]
async fn a_declared_package_that_the_manager_already_holds_is_reported_as_converged() {
    let machine = FakeMachine::default();
    machine.install_winget_package(&winget_id(POWERSHELL));

    let change_set = planned_declaring(vec![winget_package(POWERSHELL)], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_declared_package_the_manager_does_not_hold_is_reported_as_a_change() {
    let change_set =
        planned_declaring(vec![winget_package(POWERSHELL)], &FakeMachine::default()).await;

    let reason = only_drift(&change_set);
    assert!(
        matches!(reason, DriftReason::Winget(VersionDrift::NotInstalled)),
        "{reason:?}"
    );
}

#[tokio::test]
async fn one_package_the_manager_holds_does_not_make_another_one_look_held() {
    let machine = FakeMachine::default();
    machine.install_winget_package(&winget_id(POWERSHELL));

    let change_set = planned_declaring(
        vec![winget_package(POWERSHELL), winget_package("Git.Git")],
        &machine,
    )
    .await;

    only_drift(&change_set);
    let ChangeSetResource::Declared(changing) = &change_set.changes[0].resource else {
        panic!("{change_set}");
    };
    assert_eq!(*changing.declared(), winget_package("Git.Git"));
}

#[tokio::test]
async fn a_package_winget_finds_only_when_asked_for_it_by_identifier_is_reported_as_converged() {
    let machine = FakeMachine::default();
    machine.install_winget_package_matched_only_by_identifier(&winget_id("Google.AndroidStudio"));

    let change_set =
        planned_declaring(vec![winget_package("Google.AndroidStudio")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_package_winget_cannot_be_asked_about_by_identifier_is_blocked_rather_than_read_as_absent()
 {
    let machine = FakeMachine::default();
    machine.answer_reading_with(
        ReadInvocation::WingetPackage {
            id: winget_id(POWERSHELL),
        },
        CommandOutput {
            exited: Exited::Code(1),
            standard_output: String::new(),
            standard_error: "Failed when opening source(s); try the 'source reset' command"
                .to_owned(),
        },
    );

    let change_set = planned_declaring(vec![winget_package(POWERSHELL)], &machine).await;

    let Impediment::ActualStateUnreadable(UnreadableReason::WingetPackageUnasked { id, .. }) =
        only_impediment(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(*id, winget_id(POWERSHELL));
}

#[tokio::test]
async fn a_winget_package_declaring_no_version_that_winget_offers_a_newer_version_of_is_a_change_naming_both_versions()
 {
    let change_set = planned_declaring(
        vec![winget_package(SHFMT)],
        &shfmt_behind_what_winget_offers(),
    )
    .await;

    let DriftReason::Winget(drift) = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *drift,
        VersionDrift::NewerOffered {
            installed: WingetVersion::from("3.13.1"),
            newer: WingetVersion::from("3.14.1"),
        }
    );
}

#[tokio::test]
async fn a_winget_package_at_another_version_than_declared_is_a_change_naming_both_versions() {
    let change_set = planned_declaring(
        vec![winget_package_at(SHFMT, "3.12.0")],
        &shfmt_behind_what_winget_offers(),
    )
    .await;

    let DriftReason::Winget(drift) = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *drift,
        VersionDrift::AtAnotherVersion {
            installed: WingetVersion::from("3.13.1"),
            declared: WingetVersion::from("3.12.0"),
        }
    );
}

#[tokio::test]
async fn a_winget_package_declaring_a_version_is_converged_at_that_version_whatever_winget_offers()
{
    let change_set = planned_declaring(
        vec![winget_package_at(SHFMT, "3.13.1")],
        &shfmt_behind_what_winget_offers(),
    )
    .await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_winget_package_declaring_no_version_is_blocked_rather_than_converged_when_winget_cannot_list_its_upgrades()
 {
    let machine = shfmt_behind_what_winget_offers();
    machine.answer_reading_with(
        ReadInvocation::WingetUpgrades,
        CommandOutput {
            exited: Exited::Code(0x8A15_0003_u32.cast_signed()),
            standard_output: "Failed when searching source: winget\n".to_owned(),
            standard_error: String::new(),
        },
    );

    let change_set = planned_declaring(vec![winget_package(SHFMT)], &machine).await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(
            impediment,
            Impediment::ActualStateUnreadable(UnreadableReason::WingetUpgradesUnlisted { .. })
        ),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_package_whose_manager_is_absent_is_reported_as_blocked_rather_than_as_drift() {
    let machine = FakeMachine::default();
    machine.remove_tool(Tool::Winget);

    let change_set = planned_declaring(vec![winget_package(POWERSHELL)], &machine).await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(
            impediment,
            Impediment::Absent(Requirement::Tool(Tool::Winget))
        ),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_package_whose_manager_cannot_be_read_is_reported_as_blocked_rather_than_as_drift() {
    let machine = FakeMachine::default();
    machine.make_reading_fail(
        ReadInvocation::WingetInstalledPackages,
        "winget exited with an error",
    );

    let change_set = planned_declaring(vec![winget_package(POWERSHELL)], &machine).await;

    assert_eq!(
        refused_reading(&change_set),
        (
            Tool::Winget,
            &exited_with_1_saying("winget exited with an error")
        )
    );
}

#[track_caller]
fn refused_reading(change_set: &ChangeSet) -> (Tool, &FailedExit) {
    let Impediment::ActualStateUnreadable(UnreadableReason::ToolFailed { tool, failure }) =
        only_impediment(change_set)
    else {
        panic!("{change_set}");
    };
    (*tool, failure)
}

fn exited_with_1_saying(standard_error: &str) -> FailedExit {
    FailedExit {
        exited: Exited::Code(1),
        standard_error: standard_error.to_owned(),
    }
}

fn machine_holding_serena_at(installed: &str) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.install_uv_tool(
        &UvToolName::from(SERENA.to_owned()),
        &UvToolVersion::from(installed.to_owned()),
    );
    machine
}

#[tokio::test]
async fn a_uv_tool_at_the_newest_version_that_resolves_is_reported_as_converged() {
    let machine = machine_holding_serena_at("1.7.0");
    publish_serena_at_1_7_0(&machine);

    let change_set = planned_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_uv_tool_behind_the_newest_version_that_resolves_is_a_change_naming_both_versions() {
    let machine = machine_holding_serena_at("1.5.3");
    publish_serena_at_1_7_0(&machine);

    let change_set = planned_declaring(vec![uv_tool(SERENA)], &machine).await;

    let DriftReason::Uv { drift, .. } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *drift,
        VersionDrift::NewerOffered {
            installed: UvToolVersion::from("1.5.3"),
            newer: UvToolVersion::from("1.7.0"),
        }
    );
}

#[tokio::test]
async fn a_uv_tool_declaring_a_version_is_converged_at_it_whatever_newer_version_resolves() {
    let machine = machine_holding_serena_at("1.5.3");
    publish_serena_at_1_7_0(&machine);

    let change_set = planned_declaring(vec![uv_tool_at(SERENA, "1.5.3")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_uv_tool_at_another_version_than_declared_is_a_change_naming_both_versions() {
    let machine = machine_holding_serena_at("1.7.0");

    let change_set = planned_declaring(vec![uv_tool_at(SERENA, "1.5.3")], &machine).await;

    let DriftReason::Uv { drift, .. } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *drift,
        VersionDrift::AtAnotherVersion {
            installed: UvToolVersion::from("1.7.0"),
            declared: UvToolVersion::from("1.5.3"),
        }
    );
}

#[tokio::test]
async fn a_uv_tool_uv_does_not_hold_is_reported_as_a_change() {
    let machine = FakeMachine::default();
    publish_serena_at_1_7_0(&machine);

    let change_set = planned_declaring(vec![uv_tool(SERENA)], &machine).await;

    let reason = only_drift(&change_set);
    assert!(
        matches!(
            reason,
            DriftReason::Uv {
                drift: VersionDrift::NotInstalled,
                ..
            }
        ),
        "{reason:?}"
    );
}

#[tokio::test]
async fn a_uv_tool_whose_newest_version_cannot_be_asked_for_is_blocked_rather_than_converged() {
    let machine = machine_holding_serena_at("1.7.0");
    let unfetched = "error: Failed to fetch: `https://pypi.org/simple/serena-agent/`";
    machine.make_reading_fail(ReadInvocation::UvOutdatedTools, unfetched);

    let change_set = planned_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_eq!(
        refused_reading(&change_set),
        (Tool::Uv, &exited_with_1_saying(unfetched))
    );
}

async fn stryker_installed_and_declared_at(installed: &str, declared: &str) -> ChangeSet {
    let machine = FakeMachine::default();
    let stryker = "dotnet-stryker".to_owned().into();
    machine.install_dotnet_tool(&stryker, &dotnet_version(installed));
    machine.publish_dotnet_tool(&stryker, &dotnet_version("5.1.0"));
    planned_declaring(vec![dotnet_tool_at("dotnet-stryker", declared)], &machine).await
}

fn a_dotnet_version() -> impl Strategy<Value = String> {
    (0..4_u64, 0..4_u64, 0..4_u64)
        .prop_map(|(major, minor, patch)| format!("{major}.{minor}.{patch}"))
}

proptest! {
    #[test]
    fn a_dotnet_tool_installed_at_any_version_but_the_declared_one_is_a_change_naming_both(
        one in a_dotnet_version(),
        other in a_dotnet_version(),
    ) {
        prop_assume!(one != other);

        for (held, pinned) in [(&one, &other), (&other, &one)] {
            let change_set = on_a_runtime(stryker_installed_and_declared_at(held, pinned));

            let DriftReason::Dotnet(drift) = only_drift(&change_set) else {
                panic!("{change_set}");
            };
            prop_assert_eq!(
                drift,
                &VersionDrift::AtAnotherVersion {
                    installed: dotnet_version(held),
                    declared: dotnet_version(pinned),
                }
            );
        }
    }
}

#[tokio::test]
async fn a_dotnet_tool_at_its_declared_version_is_converged_whatever_newer_version_nuget_publishes()
{
    let change_set = stryker_installed_and_declared_at("5.0.0", "5.0.0").await;

    assert_converged(&change_set);
}

fn machine_holding_csharp_ls_at(installed: &str) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.install_dotnet_tool(&"csharp-ls".to_owned().into(), &dotnet_version(installed));
    machine
}

fn publish_csharp_ls_at_0_29_0(machine: &FakeMachine) {
    machine.publish_dotnet_tool(&"csharp-ls".to_owned().into(), &dotnet_version("0.29.0"));
}

#[tokio::test]
async fn a_dotnet_tool_declaring_no_version_behind_the_newest_nuget_publishes_is_a_change_naming_both_versions()
 {
    let machine = machine_holding_csharp_ls_at("0.28.0");
    publish_csharp_ls_at_0_29_0(&machine);

    let change_set = planned_declaring(vec![dotnet_tool("csharp-ls")], &machine).await;

    let DriftReason::Dotnet(drift) = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *drift,
        VersionDrift::NewerOffered {
            installed: dotnet_version("0.28.0"),
            newer: dotnet_version("0.29.0"),
        }
    );
}

#[tokio::test]
async fn a_dotnet_tool_installed_at_a_four_part_version_is_assessed_rather_than_blocked() {
    let machine = FakeMachine::default();
    let ilspycmd = "ilspycmd".to_owned().into();
    machine.install_dotnet_tool(&ilspycmd, &dotnet_version("11.3.0.10298"));
    machine.publish_dotnet_tool(&ilspycmd, &dotnet_version("11.3.0.10298"));

    let change_set = planned_declaring(vec![dotnet_tool("ilspycmd")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_dotnet_tool_declaring_no_version_at_the_newest_nuget_publishes_is_converged() {
    let machine = machine_holding_csharp_ls_at("0.29.0");
    publish_csharp_ls_at_0_29_0(&machine);

    let change_set = planned_declaring(vec![dotnet_tool("csharp-ls")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_dotnet_tool_dotnet_does_not_hold_is_reported_as_a_change() {
    let machine = FakeMachine::default();
    publish_csharp_ls_at_0_29_0(&machine);

    let change_set = planned_declaring(vec![dotnet_tool("csharp-ls")], &machine).await;

    let reason = only_drift(&change_set);
    assert!(
        matches!(reason, DriftReason::Dotnet(VersionDrift::NotInstalled)),
        "{reason:?}"
    );
}

#[tokio::test]
async fn a_dotnet_tool_declaring_no_version_whose_package_nuget_does_not_list_is_blocked_rather_than_converged()
 {
    let machine = machine_holding_csharp_ls_at("0.29.0");

    let change_set = planned_declaring(vec![dotnet_tool("csharp-ls")], &machine).await;

    assert!(matches!(
        only_impediment(&change_set),
        Impediment::ActualStateUnreadable(_)
    ));
}

async fn planned_declaring_coderabbit_findings(machine: &FakeMachine) -> ChangeSet {
    planned_declaring(
        vec![Resource::Package(Package::Dart(coderabbit_findings()))],
        machine,
    )
    .await
}

#[tokio::test]
async fn a_dart_package_dart_has_not_installed_is_reported_as_a_change() {
    let change_set =
        planned_declaring_coderabbit_findings(&machine_running_what_dart_installs()).await;

    let reason = only_drift(&change_set);
    assert!(matches!(reason, DriftReason::Dart(_)), "{reason:?}");
}

#[tokio::test]
async fn a_dart_package_installed_from_what_its_reference_names_is_reported_as_converged() {
    let machine = machine_running_what_dart_installs();
    machine.hold_dart_package_reading(&coderabbit_findings().name, Ok(DartReading::Current));

    let change_set = planned_declaring_coderabbit_findings(&machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_dart_package_whose_origin_cannot_be_asked_is_blocked_rather_than_drifted() {
    let machine = machine_running_what_dart_installs();
    let refused = FailedExit {
        exited: Exited::Code(128),
        standard_error: "Authentication failed".to_owned(),
    };
    machine.hold_dart_package_reading(
        &coderabbit_findings().name,
        Err(DartReadFailure::OriginUnlisted {
            mirror: machine
                .dart_locations()
                .mirrors()
                .join("coderabbit_findings"),
            url: "https://github.com/Alice/dotfiles.git".to_owned().into(),
            failure: refused.clone(),
        }),
    );

    let change_set = planned_declaring_coderabbit_findings(&machine).await;

    let Impediment::ActualStateUnreadable(UnreadableReason::ReadFailed(ReadFailure::Dart(
        DartReadFailure::OriginUnlisted { failure, .. },
    ))) = only_impediment(&change_set)
    else {
        panic!("{change_set}");
    };
    assert_eq!(
        (failure.exited, failure.standard_error.as_str()),
        (refused.exited, "Authentication failed")
    );
}

#[tokio::test]
async fn a_dart_package_is_blocked_while_the_directory_dart_install_writes_to_is_off_the_search_path()
 {
    let change_set = planned_declaring_coderabbit_findings(&FakeMachine::default()).await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(
            impediment,
            Impediment::Absent(Requirement::DartBinariesOnSearchPath)
        ),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_dart_package_is_blocked_on_a_machine_without_dart() {
    let machine = machine_running_what_dart_installs();
    machine.remove_tool(Tool::Dart);

    let change_set = planned_declaring_coderabbit_findings(&machine).await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(
            impediment,
            Impediment::Absent(Requirement::Tool(Tool::Dart))
        ),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_notice_is_reported_whether_or_not_anything_has_drifted() {
    let declared = DeclaredNotice::from("Sync the Android Studio settings repository");

    let change_set = planned(
        &read_out_of_a_checkout(Vec::new(), Vec::new(), vec![declared.clone()]),
        &FakeMachine::default(),
    )
    .await;

    assert!(change_set.changes.is_empty(), "{change_set}");
    assert_eq!(change_set.notices, [Notice::Declared(declared)]);
}

#[tokio::test]
async fn planning_twice_against_one_machine_produces_the_same_change_set() {
    let machine = FakeMachine::default();
    let desired_state = declaring(
        vec![
            declared_application("Neovim"),
            declared_application("Discord"),
        ],
        Vec::new(),
    );
    let planning = Reporting::opening(RunKind::Plan);

    let (first, _) = plan(&desired_state, &machine, planning.report())
        .await
        .expect("a plan");
    let (second, _) = plan(&desired_state, &machine, planning.report())
        .await
        .expect("a second plan");

    assert_eq!(first.changes.len(), 2, "{first}");
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
}

#[tokio::test]
async fn planning_leaves_the_machine_exactly_as_it_was() {
    let machine = FakeMachine::default();
    let before = machine.fingerprint();

    let change_set = planned_declaring(
        vec![declared_application("Neovim"), winget_package(POWERSHELL)],
        &machine,
    )
    .await;

    assert_eq!(change_set.changes.len(), 2, "{change_set}");
    assert_eq!(machine.fingerprint(), before);
}

fn refreshing_completions_in(shell: Shell, presence_check: Option<PresenceCheck>) -> Resource {
    Resource::Command(Command {
        shell,
        arguments: vec!["refresh-completions".to_owned()],
        presence_check,
    })
}

fn asking_after_completions() -> Vec<String> {
    vec!["completions".to_owned(), "--status".to_owned()]
}

fn completions_are_ready(shell: Shell) -> PresenceCheck {
    PresenceCheck::CommandOutputContains {
        shell,
        arguments: asking_after_completions(),
        contains: "ready".to_owned(),
    }
}

fn refreshing_completions_checked_through(shell: Shell) -> Resource {
    refreshing_completions_in(Shell::Bash, Some(completions_are_ready(shell)))
}

#[tokio::test]
async fn a_command_without_a_presence_check_is_reported_as_changing_on_every_run() {
    let change_set = planned_declaring(
        vec![refreshing_completions_in(Shell::Bash, None)],
        &FakeMachine::default(),
    )
    .await;

    let reason = only_drift(&change_set);
    assert!(matches!(reason, DriftReason::NoPresenceCheck), "{reason:?}");
}

#[tokio::test]
async fn a_command_whose_declared_check_already_passes_is_reported_as_converged() {
    let machine = FakeMachine::default();
    machine.print_when_checked(
        Shell::Bash,
        asking_after_completions(),
        "completions: ready",
    );

    let change_set = planned_declaring(
        vec![refreshing_completions_checked_through(Shell::Bash)],
        &machine,
    )
    .await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_command_whose_declared_check_does_not_pass_yet_is_reported_as_a_change() {
    let machine = FakeMachine::default();
    machine.print_when_checked(
        Shell::Bash,
        asking_after_completions(),
        "completions: absent",
    );

    let change_set = planned_declaring(
        vec![refreshing_completions_checked_through(Shell::Bash)],
        &machine,
    )
    .await;

    let DriftReason::NotYetDone { presence_check } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(*presence_check, completions_are_ready(Shell::Bash));
}

#[tokio::test]
async fn a_command_whose_presence_check_cannot_be_run_is_blocked_rather_than_drifted() {
    let machine = FakeMachine::default();
    machine.make_check_fail_to_run(Shell::Bash, asking_after_completions());

    let change_set = planned_declaring(
        vec![refreshing_completions_checked_through(Shell::Bash)],
        &machine,
    )
    .await;

    assert!(matches!(
        only_impediment(&change_set),
        Impediment::ActualStateUnreadable(_)
    ));
}

fn machine_whose_completions_are_ready_through_wsl() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.print_when_checked(Shell::Wsl, asking_after_completions(), "completions: ready");
    machine
}

#[tokio::test]
async fn a_command_checked_through_wsl_is_blocked_without_it_which_is_what_runs_the_check() {
    let machine = machine_whose_completions_are_ready_through_wsl();
    machine.remove_tool(Tool::Wsl);

    let change_set = planned_declaring(
        vec![refreshing_completions_checked_through(Shell::Wsl)],
        &machine,
    )
    .await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(impediment, Impediment::Absent(Requirement::Tool(Tool::Wsl))),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_command_checked_through_wsl_is_converged_when_wsl_is_there_to_run_the_check() {
    let change_set = planned_declaring(
        vec![refreshing_completions_checked_through(Shell::Wsl)],
        &machine_whose_completions_are_ready_through_wsl(),
    )
    .await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_command_run_in_powershell_is_blocked_without_pwsh_which_is_what_runs_it() {
    let machine = FakeMachine::default();
    machine.remove_tool(Tool::PowerShell);

    let change_set = planned_declaring(
        vec![refreshing_completions_in(Shell::PowerShell, None)],
        &machine,
    )
    .await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(
            impediment,
            Impediment::Absent(Requirement::Tool(Tool::PowerShell))
        ),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_command_run_in_powershell_is_a_change_when_pwsh_is_there_to_run_it() {
    let change_set = planned_declaring(
        vec![refreshing_completions_in(Shell::PowerShell, None)],
        &FakeMachine::default(),
    )
    .await;

    let reason = only_drift(&change_set);
    assert!(matches!(reason, DriftReason::NoPresenceCheck), "{reason:?}");
}

#[tokio::test]
async fn every_binary_an_earlier_build_left_behind_that_no_member_declares_is_planned_for_removal()
{
    let machine = machine_with_stop_gate_installed();
    hold_a_binary_an_earlier_build_left(&machine, "sweep");
    hold_a_binary_an_earlier_build_left(&machine, "reach");

    let change_set = planned(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_eq!(change_set.withdrawals.len(), 2, "{change_set}");
}

#[tokio::test]
async fn a_binary_cargo_records_is_never_asked_for_its_version() {
    let machine = machine_with_stop_gate_installed();
    machine.install_registry_crate(&package("ripgrep"), &crate_version("1.0.0"));
    hold_a_binary_an_earlier_build_left(&machine, "ripgrep");
    let asked_for = |name: &str| {
        machine.cargo_binaries_directory().join(
            BinaryName::try_from(name)
                .expect("a binary name")
                .file_name(),
        )
    };

    planned(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    let asked = machine.versions_asked();
    assert!(asked.contains(&asked_for("stop-gate")), "{asked:?}");
    assert!(!asked.contains(&asked_for("ripgrep")), "{asked:?}");
}

fn members_changing_in(change_set: &ChangeSet) -> Vec<String> {
    change_set
        .changes
        .iter()
        .filter(|change| matches!(change.resource, ChangeSetResource::Member(_)))
        .map(|change| change.resource.name())
        .collect()
}

#[tokio::test]
async fn a_workspace_crate_is_blocked_while_cargos_bin_directory_is_not_on_the_search_path() {
    let machine = machine_with_the_workspace_cloned(&["stop-gate"]);
    machine.clear_the_search_path();
    machine.hold_user_search_path_entry(machine.binaries_directory());

    let change_set = planned(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_eq!(members_changing_in(&change_set), Vec::<String>::new());
    let [blocked] = change_set.blocked.as_slice() else {
        panic!("{change_set}");
    };
    assert_eq!(blocked.resource.name(), "stop-gate");
    assert!(
        matches!(
            blocked.impediment,
            Impediment::Absent(Requirement::CargoBinariesOnSearchPath)
        ),
        "{blocked:?}"
    );
}

#[tokio::test]
async fn a_crate_added_to_the_workspace_is_planned_without_the_configuration_changing() {
    let machine = machine_with_stop_gate_installed();
    let configuration = building_the_dotfiles_workspace(Vec::new());
    let before = planned(&configuration, &machine).await;
    hold_the_workspace(&machine, &["stop-gate", "claude-statusline"]);

    let after = planned(&configuration, &machine).await;

    assert_converged(&before);
    assert_eq!(members_changing_in(&after), ["claude-statusline"]);
}

#[tokio::test]
async fn a_workspace_whose_repository_is_not_cloned_yet_is_named_as_uncloned() {
    let machine = FakeMachine::default();
    hold_the_workspace(&machine, &["stop-gate"]);

    let change_set = planned(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert!(change_set.changes.is_empty(), "{change_set}");
    assert!(!change_set.is_converged(), "{change_set}");
    let [uncloned] = change_set.uncloned.as_slice() else {
        panic!("{change_set}");
    };
    assert_eq!(uncloned.source().repository(), Some(&dotfiles_repository()));
}

#[tokio::test]
async fn a_workspace_crate_is_blocked_without_git_which_is_what_fetches_the_repository_it_installs_from()
 {
    let machine = machine_with_the_workspace_cloned(&["stop-gate"]);
    machine.remove_tool(Tool::Git);

    let change_set = planned(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    let impediment = only_impediment(&change_set);
    assert!(
        matches!(impediment, Impediment::Absent(Requirement::Tool(Tool::Git))),
        "{impediment:?}"
    );
}

#[tokio::test]
async fn a_crate_from_the_registry_needs_no_git_since_nothing_is_fetched_to_install_it() {
    let machine = FakeMachine::default();
    machine.remove_tool(Tool::Git);

    let change_set = planned_declaring(vec![cargo_package("ripgrep")], &machine).await;

    let reason = only_drift(&change_set);
    assert!(
        matches!(reason, DriftReason::Cargo(VersionDrift::NotInstalled)),
        "{reason:?}"
    );
}

fn machine_holding_ripgrep_at_15_1_0() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.install_registry_crate(&package("ripgrep"), &crate_version("15.1.0"));
    machine
}

#[tokio::test]
async fn a_cargo_package_declaring_no_version_is_converged_at_the_newest_version_crates_io_publishes()
 {
    let machine = machine_holding_ripgrep_at_15_1_0();
    machine.publish_crate(&package("ripgrep"), &crate_version("15.1.0"));

    let change_set = planned_declaring(vec![cargo_package("ripgrep")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_cargo_package_installed_ahead_of_the_newest_version_crates_io_publishes_is_converged() {
    let machine = machine_holding_ripgrep_at_15_1_0();
    machine.publish_crate(&package("ripgrep"), &crate_version("15.0.9"));

    let change_set = planned_declaring(vec![cargo_package("ripgrep")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_cargo_package_behind_the_newest_version_crates_io_publishes_is_a_change_naming_both_versions()
 {
    let machine = machine_holding_ripgrep_at_15_1_0();
    machine.publish_crate(&package("ripgrep"), &crate_version("15.1.1"));

    let change_set = planned_declaring(vec![cargo_package("ripgrep")], &machine).await;

    let DriftReason::Cargo(drift) = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *drift,
        VersionDrift::NewerOffered {
            installed: crate_version("15.1.0"),
            newer: crate_version("15.1.1"),
        }
    );
}

#[tokio::test]
async fn a_cargo_package_declaring_no_version_is_blocked_rather_than_converged_when_crates_io_cannot_be_asked()
 {
    let machine = machine_holding_ripgrep_at_15_1_0();
    machine.make_crates_io_refuse_to_list(package("ripgrep"), StatusCode::SERVICE_UNAVAILABLE);

    let change_set = planned_declaring(vec![cargo_package("ripgrep")], &machine).await;

    assert!(matches!(
        only_impediment(&change_set),
        Impediment::ActualStateUnreadable(_)
    ));
}

#[tokio::test]
async fn an_environment_variable_the_machine_does_not_set_is_reported_as_a_change() {
    let change_set = planned_declaring(
        vec![environment_variable("EDITOR", "nvim")],
        &FakeMachine::default(),
    )
    .await;

    let reason = only_drift(&change_set);
    assert!(matches!(reason, DriftReason::VariableUnset), "{reason:?}");
}

fn machine_setting_editor_to(value: &str) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.hold_environment_variable(&variable_named("EDITOR"), &VariableValue::from(value));
    machine
}

#[tokio::test]
async fn an_environment_variable_already_set_to_the_declared_value_is_reported_as_converged() {
    let change_set = planned_declaring(
        vec![environment_variable("EDITOR", "nvim")],
        &machine_setting_editor_to("nvim"),
    )
    .await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn an_environment_variable_set_to_something_else_is_a_change_naming_what_it_is_set_to() {
    let change_set = planned_declaring(
        vec![environment_variable("EDITOR", "nvim")],
        &machine_setting_editor_to("notepad"),
    )
    .await;

    let DriftReason::VariableSetTo(held) = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(*held, VariableValue::from("notepad"));
}

#[tokio::test]
async fn an_environment_variable_naming_another_is_a_change_where_windows_would_never_expand_it() {
    let machine = FakeMachine::default();
    machine.store_environment_variable(
        &variable_named("TOOLS"),
        SetVariable::AsPlainText(VariableValue::from("%USERPROFILE%/tools")),
    );

    let change_set = planned_declaring(
        vec![environment_variable("TOOLS", "%USERPROFILE%/tools")],
        &machine,
    )
    .await;

    let reason = only_drift(&change_set);
    assert!(
        matches!(reason, DriftReason::VariableNeverExpanded(_)),
        "{reason:?}"
    );
}

#[tokio::test]
async fn a_directory_absent_from_the_search_path_is_reported_as_a_change() {
    let machine = FakeMachine::default();

    let change_set =
        planned_declaring(vec![search_path_entry_under_home("tools/bin")], &machine).await;

    let DriftReason::NotOnSearchPath { directory } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(*directory, machine.home_directory().join("tools/bin"));
}

#[tokio::test]
async fn a_directory_already_on_alices_own_search_path_is_reported_as_converged() {
    let machine = FakeMachine::default();
    machine.hold_user_search_path_entry(machine.home_directory().join("tools/bin"));

    let change_set =
        planned_declaring(vec![search_path_entry_under_home("tools/bin")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn a_directory_the_machine_wide_search_path_carries_is_reported_as_converged() {
    let machine = FakeMachine::default();
    machine.hold_machine_search_path_entry(machine.home_directory().join("tools/bin"));

    let change_set =
        planned_declaring(vec![search_path_entry_under_home("tools/bin")], &machine).await;

    assert_converged(&change_set);
}

#[tokio::test]
async fn the_directory_this_program_installs_binaries_into_is_planned_without_being_declared() {
    let machine = FakeMachine::default();
    machine.clear_the_search_path();

    let change_set = planned_declaring(Vec::new(), &machine).await;

    let absent: Vec<&PathBuf> = change_set
        .changes
        .iter()
        .map(|change| match &change.reason {
            DriftReason::NotOnSearchPath { directory } => directory,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(absent.len(), 2, "{change_set}");
    assert!(
        absent.contains(&&machine.binaries_directory()),
        "{change_set}"
    );
}

struct LinkedCheckout {
    _beneath: tempfile::TempDir,
    checkout: PathBuf,
    machine: FakeMachine,
}

fn checkout_already_linked_at_gitconfig() -> LinkedCheckout {
    let machine = FakeMachine::default();
    let beneath = tempfile::tempdir().expect("a directory to write a checkout into");
    let configurations = write_configurations(
        beneath.path(),
        &[document_for_every_machine("", GITCONFIG_LINK)],
    );
    let checkout = checkout_around(&configurations).to_path_buf();
    let linked = checkout.join("gitconfig/.gitconfig");
    machine.add_own_file(linked.clone());
    machine.add_link(machine.home_directory().join(".gitconfig"), linked);
    LinkedCheckout {
        _beneath: beneath,
        checkout,
        machine,
    }
}

#[tokio::test]
async fn a_link_already_into_the_checkout_a_relative_source_names_is_planned_as_converged() {
    let linked = checkout_already_linked_at_gitconfig();
    let source = source_named_in(&linked.checkout, Path::new("config"));

    let change_set = planned(
        &loaded_for_a_personal_machine(source, &linked.machine).await,
        &linked.machine,
    )
    .await;

    assert_eq!(links_converged_in(&change_set), [Path::new(".gitconfig")]);
}

#[tokio::test]
async fn a_link_already_into_the_checkout_a_source_names_from_a_checkout_beside_it_is_planned_as_converged()
 {
    let linked = checkout_already_linked_at_gitconfig();
    let beside = linked.checkout.with_file_name("beside");
    fs::create_dir_all(beside.join(".git")).expect("a checkout beside Alice's");
    let through_the_parent = Path::new("..")
        .join(linked.checkout.file_name().expect("a named checkout"))
        .join("config");
    let source = source_named_in(&beside, &through_the_parent);

    let change_set = planned(
        &loaded_for_a_personal_machine(source, &linked.machine).await,
        &linked.machine,
    )
    .await;

    assert_eq!(links_converged_in(&change_set), [Path::new(".gitconfig")]);
}

#[tokio::test]
async fn a_link_into_another_checkout_is_reported_with_where_it_should_resolve_instead() {
    let machine = FakeMachine::default();
    machine.add_link(
        machine.home_directory().join(".gitconfig"),
        filesystem_root().join("Repositories/dotfiles/gitconfig/.gitconfig"),
    );

    let change_set = planned_declaring(
        vec![symlink_from_the_dotfiles_repository(
            "gitconfig/.gitconfig",
            ".gitconfig",
        )],
        &machine,
    )
    .await;

    let DriftReason::LinksElsewhere { source_path, .. } = only_drift(&change_set) else {
        panic!("{change_set}");
    };
    assert_eq!(
        *source_path,
        dotfiles_repository_path().join("gitconfig/.gitconfig")
    );
}
