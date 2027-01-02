use {
    crate::{
        declarations::{
            A_NEWER_CONFIGURATOR, EARLIER_WORKSPACE_REVISION, GITCONFIG_LINK, HELD_BEFORE,
            HELD_NOW, RIPGREP, Reporting, SERENA, SHFMT, THE_PERSONAL_ESTATE, UNKNOWN_REVISION,
            WORKSPACE_REVISION, building_the_dotfiles_workspace, cargo_package, cargo_package_at,
            checkout_around, claude_registration, clone_directory_of, coderabbit_findings, commit,
            crate_version, declared_application, declaring, document_for_every_machine,
            dotfiles_repository, dotnet_tool, dotnet_tool_at, dotnet_version, enacted,
            environment_variable, hold_a_binary_an_earlier_build_left, hold_a_binary_built_from,
            hold_cargos_record_of, hold_the_personal_estate_in, hold_the_workspace,
            linked_under_home, links_converged_in, loaded_for_a_personal_machine,
            machine_running_what_dart_installs, machine_with_stop_gate_installed,
            machine_with_the_workspace_cloned, named_repository, neovim, package, planned,
            publish_release, publish_serena_at_1_7_0, read_from_alice_and_her_employer,
            read_out_of_a_checkout, read_out_of_the_dotfiles_repository, released_binary,
            repository, search_path_entry, search_path_entry_under_home, serena,
            serena_started_for_an_ide, shfmt_behind_what_winget_offers, source_named_in,
            symlink_from_a_declared_repository, symlink_from_the_dotfiles_repository, uv_tool,
            uv_tool_at, variable_named, winget_package, winget_package_at, workspace_at,
            write_configurations,
        },
        fake_machine::{
            CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED, CargoCommand, FakeMachine,
            LauncherCopy, dotfiles_repository_path, repositories_root,
        },
    },
    configuration::{
        Application, ApplicationName, ApplicationSource, AssetPattern, CargoPackage, CargoSource,
        CargoWorkspace, CloneDepth, Command, DeclaredNotice, GitHubRepository, Installer,
        MachineManifest, Notice, Package, PackageCurrency, PresenceCheck, PythonInterpreter,
        RepositoryClone, Resource, SearchPathDirectory, Shell, Tool, UnattributedBinary,
        UvToolName, UvToolPackage, UvToolVersion, VariableValue, Version, WingetPackageId,
        WingetVersion,
    },
    dotfiles_configurator::{
        confirmation::Operator,
        convergence::{
            ApplyOutcome, Enactment, Withdrawal,
            apply::{AlreadyTookOver, FailureReason, Unplanned, apply},
            converge::{NothingAtTheSource, RegistrationLost, RegistrationNotRemoved},
            resolve::WorkspaceUnread,
        },
        currency::SelfReplacement,
        desired_state::DesiredState,
        ending::Convergence,
        machine::{CommandFailed, CommandOutput, Exited, ReadMachine, dart_reading::DartReading},
        prerequisite::SigningIn,
        reporting::RunKind,
    },
    estates::Account,
    git_names::Commit,
    machine_manifest_document::RepositoriesRoot,
    std::{
        num::NonZeroU32,
        path::{Path, PathBuf},
    },
};

async fn applied(desired_state: &DesiredState, machine: &FakeMachine) -> ApplyOutcome {
    enacted(desired_state, machine, &Reporting::opening(RunKind::Apply)).await
}

async fn applied_declaring(resources: Vec<Resource>, machine: &FakeMachine) -> ApplyOutcome {
    applied(&declaring(resources, Vec::new()), machine).await
}

async fn run_replacing_itself(
    desired_state: &DesiredState,
    machine: &FakeMachine,
    self_replacement: SelfReplacement,
) -> anyhow::Result<Enactment> {
    run_reported_to(
        &Reporting::opening(RunKind::Apply),
        desired_state,
        machine,
        self_replacement,
    )
    .await
}

async fn run_reported_to(
    reporting: &Reporting,
    desired_state: &DesiredState,
    machine: &FakeMachine,
    self_replacement: SelfReplacement,
) -> anyhow::Result<Enactment> {
    apply(
        reporting.alone(),
        desired_state,
        machine,
        reporting.report(),
        &Operator::AnsweredInAdvance,
        &SigningIn::none(),
        &self_replacement,
    )
    .await
}

#[track_caller]
fn assert_converged(outcome: &ApplyOutcome) {
    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
}

#[track_caller]
fn assert_held_alone(outcome: &ApplyOutcome) {
    assert_eq!(
        (outcome.work.held.len(), outcome.work.failed.len()),
        (1, 0),
        "{outcome:?}"
    );
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[track_caller]
fn assert_failed_alone(outcome: &ApplyOutcome) {
    assert_eq!(
        (outcome.work.failed.len(), outcome.work.held.len()),
        (1, 0),
        "{outcome:?}"
    );
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[track_caller]
fn only_error_of(outcome: &ApplyOutcome) -> &anyhow::Error {
    let [failure] = &outcome.work.failed[..] else {
        panic!("expected one failure, got {outcome:?}");
    };
    match &failure.reason {
        FailureReason::Error(error) => error,
        FailureReason::Refused(refusal) => panic!("{refusal:?}"),
    }
}

#[tokio::test]
async fn applying_to_a_machine_with_no_drift_changes_nothing() {
    let machine = FakeMachine::default();
    machine.install_application(&neovim());
    let before = machine.fingerprint();

    let outcome = applied_declaring(vec![declared_application("Neovim")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn a_build_behind_its_own_latest_release_installs_the_newer_one_over_itself() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);

    let enactment = run_replacing_itself(
        &declaring(Vec::new(), Vec::new()),
        &machine,
        SelfReplacement::Available,
    )
    .await
    .expect("an apply that runs");

    assert!(
        matches!(enactment, Enactment::ReplacedItself { .. }),
        "{enactment:?}"
    );
    let printed = machine
        .configurator_reports()
        .expect("the configurator is installed in the tool directory");
    assert!(printed.ends_with(A_NEWER_CONFIGURATOR), "{printed}");
}

#[tokio::test]
async fn nothing_after_the_configurators_own_update_is_converged_by_the_build_it_replaced() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);

    let enactment = run_replacing_itself(
        &declaring(vec![declared_application("Neovim")], Vec::new()),
        &machine,
        SelfReplacement::Available,
    )
    .await
    .expect("an apply that runs");

    assert!(
        matches!(enactment, Enactment::ReplacedItself { .. }),
        "{enactment:?}"
    );
    assert!(!machine.application_is_installed(&neovim()));
}

async fn carried_on_by_the_build_that_replaced_3_18_0(
    resources: Vec<Resource>,
    machine: &FakeMachine,
) -> ApplyOutcome {
    let replaced = Version::try_from("3.18.0").expect("a version");
    let enactment = run_replacing_itself(
        &declaring(resources, Vec::new()),
        machine,
        SelfReplacement::Spent { replaced },
    )
    .await
    .expect("an apply that runs");

    match enactment {
        Enactment::Enacted(outcome) => *outcome,
        Enactment::ReplacedItself { .. } | Enactment::Declined(_) => panic!("{enactment:?}"),
    }
}

#[tokio::test]
async fn a_newer_configurator_that_still_reads_as_behind_is_not_installed_again_in_the_same_run() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);

    let outcome = carried_on_by_the_build_that_replaced_3_18_0(Vec::new(), &machine).await;

    let AlreadyTookOver { replaced, .. } = only_error_of(&outcome)
        .downcast_ref()
        .expect("a build that already took over");
    assert_eq!(*replaced, Version::try_from("3.18.0").unwrap());
    let printed = machine
        .configurator_reports()
        .expect("the configurator is installed in the tool directory");
    assert!(
        printed.ends_with(CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED),
        "{printed}"
    );
}

#[tokio::test]
async fn the_build_that_took_over_a_run_converges_the_rest_of_it() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);

    carried_on_by_the_build_that_replaced_3_18_0(vec![declared_application("Neovim")], &machine)
        .await;

    assert!(machine.application_is_installed(&neovim()));
}

#[tokio::test]
async fn a_build_that_cannot_replace_its_own_running_image_is_held_rather_than_reported_as_updated()
{
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);
    machine.own_binary_is_executing_and_will_not_release();

    let outcome = applied_declaring(Vec::new(), &machine).await;

    assert_held_alone(&outcome);
}

fn ripgrep_released_at_15_1_0() -> FakeMachine {
    let machine = FakeMachine::default();
    publish_release(&machine, RIPGREP, "v15.1.0");
    machine
}

#[tokio::test]
async fn a_released_binary_is_installed_under_the_name_its_archive_entry_carries() {
    let machine = ripgrep_released_at_15_1_0();

    let outcome = applied_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    assert_converged(&outcome);
    assert!(machine.path_exists(&machine.binaries_directory().join("rg.exe")));
}

#[tokio::test]
async fn a_binary_whose_version_cannot_be_read_is_left_alone_rather_than_installed_over() {
    let machine = ripgrep_released_at_15_1_0();
    let binary = machine.binaries_directory().join("rg.exe");
    machine.hold_binary(binary.clone(), "ripgrep version 15.1.0".to_owned());

    let outcome = applied_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    assert_eq!(outcome.left.blocked.len(), 1, "{outcome:?}");
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
    assert_eq!(
        machine.binary_reports(&binary).as_deref(),
        Some("ripgrep version 15.1.0")
    );
}

#[tokio::test]
async fn a_released_binary_behind_the_latest_release_is_replaced_by_it() {
    let machine = ripgrep_released_at_15_1_0();
    let binary = machine.binaries_directory().join("rg.exe");
    machine.hold_binary(binary.clone(), "ripgrep 14.0.0".to_owned());

    let outcome = applied_declaring(vec![released_binary("rg.exe", RIPGREP)], &machine).await;

    assert_converged(&outcome);
    let printed = machine
        .binary_reports(&binary)
        .expect("the binary is installed");
    assert!(printed.contains("15.1.0"), "{printed}");
}

#[tokio::test]
async fn a_resource_that_fails_to_converge_does_not_stop_the_ones_declared_after_it() {
    let machine = FakeMachine::default();
    machine.make_installing_fail(&ApplicationName::from("Broken"));

    let outcome = applied_declaring(
        vec![
            declared_application("Broken"),
            declared_application("Discord"),
        ],
        &machine,
    )
    .await;

    assert_failed_alone(&outcome);
    assert!(machine.application_is_installed(&ApplicationName::from("Discord")));
}

#[tokio::test]
async fn withdrawing_a_declaration_leaves_what_it_created_on_the_machine() {
    let machine = FakeMachine::default();
    applied_declaring(vec![declared_application("Neovim")], &machine).await;

    let outcome = applied_declaring(Vec::new(), &machine).await;

    assert_converged(&outcome);
    assert!(machine.application_is_installed(&neovim()));
}

#[tokio::test]
async fn a_failing_resource_is_attempted_once_rather_than_again_and_again() {
    let machine = FakeMachine::default();
    let broken = ApplicationName::from("Broken");
    machine.make_installing_fail(&broken);

    let outcome = applied_declaring(
        vec![
            declared_application("Broken"),
            declared_application("Discord"),
        ],
        &machine,
    )
    .await;

    assert!(outcome.work.passes > 1, "{outcome:?}");
    assert_eq!(machine.install_attempts(&broken), 1);
}

#[tokio::test]
async fn an_installer_that_reports_success_without_installing_is_not_called_converged() {
    let machine = FakeMachine::default();
    machine.make_installing_silently_do_nothing(&ApplicationName::from("Silent"));

    let outcome = applied_declaring(vec![declared_application("Silent")], &machine).await;

    assert_eq!(outcome.left.unverified.len(), 1, "{outcome:?}");
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

fn serena_agent() -> UvToolName {
    SERENA.to_owned().into()
}

fn uv_version(version: &str) -> UvToolVersion {
    version.to_owned().into()
}

fn serena_resolving_to_1_7_0() -> FakeMachine {
    let machine = FakeMachine::default();
    publish_serena_at_1_7_0(&machine);
    machine
}

fn serena_behind_the_newest() -> FakeMachine {
    let machine = serena_resolving_to_1_7_0();
    machine.install_uv_tool(&serena_agent(), &uv_version("1.5.3"));
    machine
}

#[tokio::test]
async fn a_uv_tool_uv_does_not_hold_is_installed_at_the_newest_version_that_resolves() {
    let machine = serena_resolving_to_1_7_0();

    let outcome = applied_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.uv_tool_version(&serena_agent()),
        Some(uv_version("1.7.0"))
    );
}

#[tokio::test]
async fn a_uv_tool_behind_the_newest_version_that_resolves_is_upgraded_to_it() {
    let machine = serena_behind_the_newest();

    let outcome = applied_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.uv_tool_version(&serena_agent()),
        Some(uv_version("1.7.0"))
    );
}

#[tokio::test]
async fn a_uv_tool_pinned_by_an_earlier_declaration_and_now_declaring_no_version_reaches_the_newest_version()
 {
    let machine = serena_resolving_to_1_7_0();
    machine.install_uv_tool_pinned(&serena_agent(), &uv_version("1.5.3"));

    let outcome = applied_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.uv_tool_version(&serena_agent()),
        Some(uv_version("1.7.0"))
    );
}

#[tokio::test]
async fn a_uv_tool_at_another_version_than_declared_is_moved_to_the_declared_one() {
    let machine = serena_resolving_to_1_7_0();
    machine.install_uv_tool(&serena_agent(), &uv_version("1.7.0"));

    let outcome = applied_declaring(vec![uv_tool_at(SERENA, "1.5.3")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.uv_tool_version(&serena_agent()),
        Some(uv_version("1.5.3"))
    );
}

#[tokio::test]
async fn a_uv_tool_declaring_an_interpreter_is_installed_into_an_environment_built_with_it() {
    let machine = serena_resolving_to_1_7_0();
    let python = PythonInterpreter::from("3.13".to_owned());
    let built_with_it = Resource::Package(Package::UvTool(UvToolPackage {
        name: serena_agent(),
        python: Some(python.clone()),
        version: PackageCurrency::Latest,
    }));

    applied_declaring(vec![built_with_it], &machine).await;

    assert_eq!(machine.uv_tool_interpreter(&serena_agent()), Some(python));
}

#[tokio::test]
async fn a_uv_tool_upgraded_while_it_runs_converges_when_its_running_launcher_is_already_the_new_one()
 {
    let machine = serena_behind_the_newest();
    machine.run_uv_tool_launcher(&serena_agent(), LauncherCopy::Identical);

    let outcome = applied_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.uv_tool_version(&serena_agent()),
        Some(uv_version("1.7.0"))
    );
}

#[tokio::test]
async fn a_uv_tool_upgraded_while_it_runs_is_held_when_the_upgrade_would_change_its_running_launcher()
 {
    let machine = serena_behind_the_newest();
    machine.run_uv_tool_launcher(&serena_agent(), LauncherCopy::Differs);

    let outcome = applied_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_held_alone(&outcome);
}

#[tokio::test]
async fn a_uv_tool_whose_upgrade_fails_for_any_other_reason_is_reported_as_failed() {
    let machine = serena_behind_the_newest();
    machine.make_uv_tool_upgrade_fail(&serena_agent());

    let outcome = applied_declaring(vec![uv_tool(SERENA)], &machine).await;

    assert_failed_alone(&outcome);
}

#[tokio::test]
async fn a_dotnet_tool_dotnet_does_not_hold_is_installed_at_the_newest_version_nuget_publishes() {
    let machine = FakeMachine::default();
    let csharp_ls = "csharp-ls".to_owned().into();
    machine.publish_dotnet_tool(&csharp_ls, &dotnet_version("0.29.0"));

    let outcome = applied_declaring(vec![dotnet_tool("csharp-ls")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.dotnet_tool_version(&csharp_ls),
        Some(dotnet_version("0.29.0"))
    );
}

#[tokio::test]
async fn a_dotnet_tool_declaring_no_version_behind_the_newest_nuget_publishes_is_updated_to_it() {
    let machine = FakeMachine::default();
    let csharp_ls = "csharp-ls".to_owned().into();
    machine.install_dotnet_tool(&csharp_ls, &dotnet_version("0.28.0"));
    machine.publish_dotnet_tool(&csharp_ls, &dotnet_version("0.29.0"));

    let outcome = applied_declaring(vec![dotnet_tool("csharp-ls")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.dotnet_tool_version(&csharp_ls),
        Some(dotnet_version("0.29.0"))
    );
}

#[tokio::test]
async fn a_dotnet_tool_installed_at_a_newer_version_than_declared_is_moved_back_to_the_declared_one()
 {
    let machine = FakeMachine::default();
    let stryker = "dotnet-stryker".to_owned().into();
    machine.install_dotnet_tool(&stryker, &dotnet_version("5.1.0"));

    let outcome =
        applied_declaring(vec![dotnet_tool_at("dotnet-stryker", "5.0.0")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.dotnet_tool_version(&stryker),
        Some(dotnet_version("5.0.0"))
    );
}

#[tokio::test]
async fn a_cargo_package_pinned_to_a_version_is_installed_at_that_version() {
    let machine = FakeMachine::default();

    let outcome =
        applied_declaring(vec![cargo_package_at("cargo-mutants", "27.1.0")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.registry_crate_version(&package("cargo-mutants")),
        Some(crate_version("27.1.0"))
    );
}

#[tokio::test]
async fn a_cargo_package_installed_at_another_version_than_declared_is_reinstalled_at_the_declared_one()
 {
    let machine = FakeMachine::default();
    machine.install_registry_crate(&package("cargo-mutants"), &crate_version("27.0.0"));

    let outcome =
        applied_declaring(vec![cargo_package_at("cargo-mutants", "27.1.0")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.registry_crate_version(&package("cargo-mutants")),
        Some(crate_version("27.1.0"))
    );
}

#[tokio::test]
async fn a_cargo_package_declaring_no_version_behind_the_newest_crates_io_publishes_is_upgraded_to_it()
 {
    let machine = FakeMachine::default();
    machine.install_registry_crate(&package("ripgrep"), &crate_version("14.1.1"));
    machine.publish_crate(&package("ripgrep"), &crate_version("15.1.0"));

    let outcome = applied_declaring(vec![cargo_package("ripgrep")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.registry_crate_version(&package("ripgrep")),
        Some(crate_version("15.1.0"))
    );
}

fn stop_gate_from_its_folder() -> Resource {
    Resource::Package(Package::Cargo(CargoPackage {
        crate_name: package("stop-gate"),
        source: CargoSource::Path {
            path: dotfiles_repository_path().join("tools/stop-gate"),
        },
    }))
}

#[tokio::test]
async fn a_cargo_package_declared_from_a_folder_is_installed_from_the_crate_that_folder_holds() {
    let machine = FakeMachine::default();
    machine.hold_crate_in_folder(
        dotfiles_repository_path().join("tools/stop-gate"),
        &package("stop-gate"),
    );

    let outcome = applied_declaring(vec![stop_gate_from_its_folder()], &machine).await;

    assert_converged(&outcome);
    assert_eq!(outcome.work.converged.len(), 1, "{outcome:?}");
}

#[tokio::test]
async fn a_cargo_package_declared_from_a_folder_holding_another_crate_is_reported_as_failed() {
    let machine = FakeMachine::default();
    machine.hold_crate_in_folder(
        dotfiles_repository_path().join("tools/stop-gate"),
        &package("session-mining"),
    );

    let outcome = applied_declaring(vec![stop_gate_from_its_folder()], &machine).await;

    assert_failed_alone(&outcome);
    let CommandFailed { output, .. } = only_error_of(&outcome)
        .downcast_ref()
        .expect("a command that failed");
    assert_eq!(output.exited, Exited::Code(101));
}

fn shfmt() -> WingetPackageId {
    SHFMT.into()
}

fn winget_version(version: &str) -> WingetVersion {
    version.into()
}

fn winget_exiting(code: u32, said: &str) -> CommandOutput {
    CommandOutput {
        exited: Exited::Code(code.cast_signed()),
        standard_output: said.to_owned(),
        standard_error: String::new(),
    }
}

#[tokio::test]
async fn a_winget_package_declaring_no_version_is_upgraded_to_the_newer_version_winget_offers() {
    let machine = shfmt_behind_what_winget_offers();

    let outcome = applied_declaring(vec![winget_package(SHFMT)], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.winget_package_version(&shfmt()),
        Some(winget_version("3.14.1"))
    );
}

#[tokio::test]
async fn a_winget_package_newer_than_the_version_declared_is_moved_back_to_it() {
    let machine = FakeMachine::default();
    machine.install_winget_package_at(&shfmt(), &winget_version("3.14.1"));

    let outcome = applied_declaring(vec![winget_package_at(SHFMT, "3.13.1")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.winget_package_version(&shfmt()),
        Some(winget_version("3.13.1"))
    );
}

#[tokio::test]
async fn a_winget_package_winget_does_not_hold_is_installed_at_the_version_declared() {
    let machine = FakeMachine::default();
    machine.offer_winget_upgrade(&shfmt(), &winget_version("3.14.1"));

    let outcome = applied_declaring(vec![winget_package_at(SHFMT, "3.13.1")], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.winget_package_version(&shfmt()),
        Some(winget_version("3.13.1"))
    );
}

#[tokio::test]
async fn a_winget_package_whose_upgrade_cannot_replace_it_while_it_runs_is_held_rather_than_failed()
{
    let machine = shfmt_behind_what_winget_offers();
    machine.refuse_winget_upgrade(
        &shfmt(),
        winget_exiting(
            0x8A15_0052,
            "Starting package install...\nAn unexpected error occurred while executing the \
             command: \nremove: Access is denied.: \"C:\\Users\\Alice\\AppData\\Local\\Microsoft\
             \\WinGet\\Packages\\mvdan.shfmt\\shfmt.exe\"\nInstaller failed with exit code: \
             0x8a150003 : Executing command failed\n",
        ),
    );

    let outcome = applied_declaring(vec![winget_package(SHFMT)], &machine).await;

    assert_held_alone(&outcome);
    assert_eq!(
        machine.winget_package_version(&shfmt()),
        Some(winget_version("3.13.1"))
    );
}

#[tokio::test]
async fn a_winget_package_whose_publisher_upgrades_it_is_held_rather_than_failed() {
    let machine = shfmt_behind_what_winget_offers();
    machine.refuse_winget_upgrade(
        &shfmt(),
        winget_exiting(1, "The package cannot be upgraded using WinGet\n"),
    );

    let outcome = applied_declaring(vec![winget_package(SHFMT)], &machine).await;

    assert_held_alone(&outcome);
}

#[tokio::test]
async fn a_winget_package_whose_upgrade_fails_for_any_other_reason_is_reported_as_failed() {
    let machine = shfmt_behind_what_winget_offers();
    machine.refuse_winget_upgrade(
        &shfmt(),
        winget_exiting(
            0x8A15_0003,
            "An unexpected error occurred while executing the command: \n",
        ),
    );

    let outcome = applied_declaring(vec![winget_package(SHFMT)], &machine).await;

    assert_failed_alone(&outcome);
}

#[tokio::test]
async fn a_dart_package_dart_has_not_installed_is_installed_from_its_repository_directory() {
    let machine = machine_running_what_dart_installs();
    let declared = coderabbit_findings();

    let outcome = applied_declaring(
        vec![Resource::Package(Package::Dart(declared.clone()))],
        &machine,
    )
    .await;

    assert_converged(&outcome);
    let mirrors = machine.read_dart_mirrors().expect("dart's mirrors");
    assert_eq!(
        machine
            .read_dart_package(&declared, &mirrors)
            .expect("a reading of the package"),
        DartReading::Current
    );
}

#[tokio::test]
async fn a_dart_package_whose_install_is_refused_while_it_runs_is_held_rather_than_failed() {
    let machine = machine_running_what_dart_installs();
    let declared = coderabbit_findings();
    machine.refuse_dart_install(
        &declared.name,
        CommandOutput {
            exited: Exited::Code(255),
            standard_output: String::new(),
            standard_error: "Deletion failed. The application might be in use.\n".to_owned(),
        },
    );

    let outcome =
        applied_declaring(vec![Resource::Package(Package::Dart(declared))], &machine).await;

    assert_held_alone(&outcome);
}

async fn refused_applying(
    desired_state: &DesiredState,
    machine: &FakeMachine,
    reporting: &Reporting,
) -> Unplanned {
    run_reported_to(
        reporting,
        desired_state,
        machine,
        SelfReplacement::Available,
    )
    .await
    .expect_err("a run that could not read every repository")
    .downcast()
    .expect("a run that could not be planned")
}

#[track_caller]
fn assert_the_dotfiles_workspace_is_unread(cause: &anyhow::Error) {
    let WorkspaceUnread { workspace, .. } = cause.downcast_ref().expect("an unread workspace");
    assert_eq!(
        workspace.source().repository(),
        Some(&dotfiles_repository())
    );
}

fn repositories_uncloned(outcome: &ApplyOutcome) -> Vec<Option<&GitHubRepository>> {
    outcome
        .left
        .uncloned
        .iter()
        .map(|workspace| workspace.source().repository())
        .collect()
}

fn from_the_dotfiles_repository_with_its_workspace(resources: Vec<Resource>) -> DesiredState {
    read_out_of_the_dotfiles_repository(
        resources,
        vec![CargoWorkspace::from(dotfiles_repository())],
        Vec::new(),
    )
}

#[tokio::test]
async fn a_symlink_waits_for_the_dotfiles_repository_and_converges_once_it_is_cloned() {
    let machine = FakeMachine::default();
    machine.repository_holds(PathBuf::from("gitconfig/.gitconfig"));
    let desired_state = read_out_of_the_dotfiles_repository(
        vec![symlink_from_the_dotfiles_repository(
            "gitconfig/.gitconfig",
            ".gitconfig",
        )],
        Vec::new(),
        Vec::new(),
    );

    let outcome = applied(&desired_state, &machine).await;

    assert_converged(&outcome);
    assert!(machine.dotfiles_repository_is_cloned());
    assert_eq!(
        linked_under_home(&machine, ".gitconfig"),
        Some(dotfiles_repository_path().join("gitconfig/.gitconfig"))
    );
}

#[tokio::test]
async fn a_workspace_whose_repository_is_still_not_cloned_at_the_last_pass_is_carried_into_the_outcome()
 {
    let machine = FakeMachine::default();
    hold_the_workspace(&machine, &["stop-gate"]);

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_eq!(
        repositories_uncloned(&outcome),
        [Some(&dotfiles_repository())]
    );
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[tokio::test]
async fn a_workspace_whose_repository_the_run_clones_is_not_carried_into_the_outcome_as_uncloned() {
    let machine = FakeMachine::default();
    hold_the_workspace(&machine, &["stop-gate"]);

    let outcome = applied(
        &from_the_dotfiles_repository_with_its_workspace(Vec::new()),
        &machine,
    )
    .await;

    assert_converged(&outcome);
    assert_eq!(repositories_uncloned(&outcome), []);
}

#[tokio::test]
async fn a_run_that_cannot_read_a_repository_it_has_just_cloned_still_reports_what_it_did() {
    let machine = FakeMachine::default();
    hold_the_workspace(&machine, &[]);
    machine.make_workspaces_unreadable();

    let reporting = Reporting::opening(RunKind::Apply);

    let refusal = refused_applying(
        &from_the_dotfiles_repository_with_its_workspace(Vec::new()),
        &machine,
        &reporting,
    )
    .await;

    let Unplanned::AfterWork { work, cause } = refusal else {
        panic!("{refusal:?}");
    };
    assert_the_dotfiles_workspace_is_unread(&cause);
    assert_eq!((work.converged.len(), work.failed.len()), (1, 0));
    let tally = reporting.tally();
    assert_eq!((tally.converged, tally.failed), (1, 0));
}

#[tokio::test]
async fn a_run_that_cannot_read_a_repository_before_it_changes_anything_says_nothing_was_applied() {
    let machine = machine_with_the_workspace_cloned(&[]);
    machine.make_workspaces_unreadable();

    let refusal = refused_applying(
        &building_the_dotfiles_workspace(Vec::new()),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let Unplanned::BeforeAnyChange { cause } = refusal else {
        panic!("{refusal:?}");
    };
    assert_the_dotfiles_workspace_is_unread(&cause);
}

fn shallow_clone_before_a_newer_commit(
    held: &[(&str, &str)],
    fetched: &[(&str, &str)],
) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.hold_shallow_clone(
        &dotfiles_repository_path(),
        CloneDepth::from(NonZeroU32::MIN),
    );
    machine.hold_cargo_workspace(
        dotfiles_repository_path(),
        workspace_at(EARLIER_WORKSPACE_REVISION, held),
    );
    machine.hold_cargo_workspace_once_deepened(
        dotfiles_repository_path(),
        workspace_at(WORKSPACE_REVISION, fetched),
    );
    machine
}

#[tokio::test]
async fn a_crate_is_built_from_the_commits_the_run_fetches_rather_than_the_ones_the_clone_held() {
    let machine = shallow_clone_before_a_newer_commit(
        &[("stop-gate", HELD_BEFORE)],
        &[("stop-gate", HELD_NOW)],
    );

    let outcome = applied(
        &from_the_dotfiles_repository_with_its_workspace(Vec::new()),
        &machine,
    )
    .await;

    assert_converged(&outcome);
    let built_from: Vec<Commit> = machine
        .cargo_commands()
        .into_iter()
        .filter_map(|command| match command {
            CargoCommand::Built {
                revision, members, ..
            } if members.contains(&package("stop-gate")) => Some(revision),
            _ => None,
        })
        .collect();
    assert_eq!(built_from, [commit(WORKSPACE_REVISION)]);
}

#[tokio::test]
async fn a_binary_the_commits_the_run_fetches_declare_again_is_not_removed() {
    let machine = shallow_clone_before_a_newer_commit(&[], &[("session-census", HELD_NOW)]);
    hold_a_binary_an_earlier_build_left(&machine, "session-census");

    let outcome = applied(
        &from_the_dotfiles_repository_with_its_workspace(Vec::new()),
        &machine,
    )
    .await;

    assert_converged(&outcome);
    assert_eq!(outcome.work.removed, []);
}

#[tokio::test]
async fn a_crate_whose_binary_is_being_executed_is_installed_over_the_image_moved_aside() {
    let machine = machine_with_the_workspace_cloned(&["claude-session"]);
    machine.execute_binary("claude-session");

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_converged(&outcome);
    assert_eq!(machine.superseded_image_count(), 1);
}

fn machine_with_a_binary_left_behind() -> FakeMachine {
    let machine = machine_with_stop_gate_installed();
    hold_a_binary_an_earlier_build_left(&machine, "session-census");
    machine
}

#[tokio::test]
async fn applying_removes_a_binary_an_earlier_build_of_the_workspace_left_behind() {
    let machine = machine_with_a_binary_left_behind();

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_converged(&outcome);
    assert!(!machine.holds_cargo_binary("session-census"));
}

#[tokio::test]
async fn a_binary_left_behind_that_is_being_executed_is_removed_by_moving_it_aside() {
    let machine = machine_with_a_binary_left_behind();
    machine.execute_binary("session-census");

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_converged(&outcome);
    assert!(!machine.holds_cargo_binary("session-census"));
    assert_eq!(machine.superseded_image_count(), 1);
}

#[tokio::test]
async fn a_binary_left_behind_that_cannot_be_moved_aside_leaves_the_machine_unconverged() {
    let machine = machine_with_a_binary_left_behind();
    machine.execute_binary_that_cannot_be_displaced("session-census");

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert!(machine.holds_cargo_binary("session-census"));
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[tokio::test]
async fn applying_keeps_a_binary_built_from_a_commit_no_declared_clone_holds_and_names_it() {
    let machine = machine_with_stop_gate_installed();
    hold_a_binary_built_from(&machine, "session-census", UNKNOWN_REVISION);

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_converged(&outcome);
    assert!(machine.holds_cargo_binary("session-census"));
    let [
        Notice::UnattributedBinary(UnattributedBinary {
            binary,
            commit: named,
            ..
        }),
    ] = outcome.work.notices.as_slice()
    else {
        panic!("{:?}", outcome.work.notices);
    };
    assert_eq!(
        (binary.as_ref(), named.as_str()),
        ("session-census", UNKNOWN_REVISION)
    );
}

#[tokio::test]
async fn applying_hands_a_member_cargo_recorded_over_to_the_commit_its_binary_reports() {
    let machine = machine_with_stop_gate_installed();
    hold_cargos_record_of(&machine, "stop-gate", &dotfiles_repository());

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_converged(&outcome);
    assert!(!machine.cargo_records_the_crate(&package("stop-gate")));
    assert!(machine.holds_cargo_binary("stop-gate"));
}

#[tokio::test]
async fn a_record_cargo_holds_whose_binary_is_already_gone_is_still_handed_over() {
    let machine = machine_with_stop_gate_installed();
    hold_cargos_record_of(&machine, "session-census", &dotfiles_repository());

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_converged(&outcome);
    assert!(!machine.cargo_records_the_crate(&package("session-census")));
}

#[tokio::test]
async fn a_record_cargo_refuses_to_give_up_leaves_the_machine_unconverged() {
    let machine = machine_with_stop_gate_installed();
    hold_cargos_record_of(&machine, "stop-gate", &dotfiles_repository());
    machine.refuse_every_uninstall();

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert!(machine.cargo_records_the_crate(&package("stop-gate")));
    assert!(machine.holds_cargo_binary("stop-gate"));
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}

#[tokio::test]
async fn a_binary_that_will_not_be_moved_aside_is_reported_as_held_rather_than_as_failed() {
    let machine = machine_with_the_workspace_cloned(&["session-mining"]);
    machine.execute_binary_that_cannot_be_displaced("session-mining");

    let outcome = applied(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert_held_alone(&outcome);
}

#[tokio::test]
async fn applying_removes_the_binary_an_earlier_run_moved_aside() {
    let machine = FakeMachine::default();
    machine.leave_superseded_image("claude-session");

    applied_declaring(Vec::new(), &machine).await;

    assert_eq!(machine.superseded_image_count(), 0);
}

#[tokio::test]
async fn applying_removes_an_image_an_earlier_run_left_in_the_tools_own_directory_too() {
    let machine = FakeMachine::default();
    machine.leave_a_superseded_image_of_the_configurator();

    applied_declaring(Vec::new(), &machine).await;

    assert_eq!(machine.superseded_image_count(), 0);
}

#[tokio::test]
async fn a_binary_still_being_executed_survives_the_sweep_rather_than_failing_the_run() {
    let machine = FakeMachine::default();
    machine.execute_binary("tool-use-statistics");
    machine.leave_superseded_image("tool-use-statistics");

    let outcome = applied_declaring(Vec::new(), &machine).await;

    assert_converged(&outcome);
    assert_eq!(machine.superseded_image_count(), 1);
}

#[tokio::test]
async fn planning_reports_the_binary_an_earlier_run_moved_aside_and_removes_nothing() {
    let machine = FakeMachine::default();
    machine.leave_superseded_image("claude-session");

    let change_set = planned(&declaring(Vec::new(), Vec::new()), &machine).await;

    let [Notice::SupersededImage(image)] = change_set.notices.as_slice() else {
        panic!("{:?}", change_set.notices);
    };
    assert!(
        image
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("claude-session")),
        "{}",
        image.display()
    );
    assert_eq!(machine.superseded_image_count(), 1);
}

#[tokio::test]
async fn a_command_without_a_presence_check_is_attempted_once_rather_than_on_every_pass() {
    let machine = FakeMachine::default();
    let refresh_completions = Resource::Command(Command {
        shell: Shell::Bash,
        arguments: vec!["refresh-completions".to_owned()],
        presence_check: None,
    });

    let outcome = applied_declaring(vec![refresh_completions], &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        machine.times_the_declared_command_ran("refresh-completions"),
        1
    );
}

#[tokio::test]
async fn a_real_file_where_a_link_should_go_is_reported_rather_than_deleted() {
    let machine = FakeMachine::default();
    machine.repository_holds(PathBuf::from("gitconfig/.gitconfig"));
    let own_file = machine.home_directory().join(".gitconfig");
    machine.add_own_file(own_file.clone());
    let desired_state = read_out_of_the_dotfiles_repository(
        vec![symlink_from_the_dotfiles_repository(
            "gitconfig/.gitconfig",
            ".gitconfig",
        )],
        Vec::new(),
        Vec::new(),
    );

    let outcome = applied(&desired_state, &machine).await;

    assert_failed_alone(&outcome);
    assert!(machine.own_file_is_intact(&own_file));
}

const RETIRED: &str = ".claude/agents/retired.md";

fn machine_with_a_dead_link_beside_a_declared_one() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.repository_holds(PathBuf::from("claude/agents/reviewer.md"));
    machine.clone_dotfiles_repository();
    machine.add_link(
        machine.home_directory().join(RETIRED),
        dotfiles_repository_path().join("claude/agents/retired.md"),
    );
    machine
}

fn linking_the_reviewer() -> DesiredState {
    read_out_of_the_dotfiles_repository(
        vec![symlink_from_the_dotfiles_repository(
            "claude/agents/reviewer.md",
            ".claude/agents/reviewer.md",
        )],
        Vec::new(),
        Vec::new(),
    )
}

#[tokio::test]
async fn applying_removes_a_dead_link_into_the_dotfiles_repository_that_nothing_declares_any_more()
{
    let machine = machine_with_a_dead_link_beside_a_declared_one();

    let outcome = applied(&linking_the_reviewer(), &machine).await;

    assert_converged(&outcome);
    assert_eq!(linked_under_home(&machine, RETIRED), None);
    assert_eq!(
        linked_under_home(&machine, ".claude/agents/reviewer.md"),
        Some(dotfiles_repository_path().join("claude/agents/reviewer.md"))
    );
}

#[tokio::test]
async fn planning_names_a_dead_link_it_would_remove_and_removes_nothing() {
    let machine = machine_with_a_dead_link_beside_a_declared_one();
    let before = machine.fingerprint();

    let change_set = planned(&linking_the_reviewer(), &machine).await;

    assert_eq!(
        change_set.withdrawals,
        [Withdrawal::Unlink {
            link_path: machine.home_directory().join(RETIRED),
            target: dotfiles_repository_path().join("claude/agents/retired.md"),
            repository: dotfiles_repository_path(),
        }]
    );
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn a_dead_link_that_will_not_be_removed_leaves_the_machine_unconverged() {
    let machine = machine_with_a_dead_link_beside_a_declared_one();
    machine.refuse_to_remove_links();

    let outcome = applied(&linking_the_reviewer(), &machine).await;

    assert_eq!(outcome.left.unremoved.len(), 1, "{outcome:?}");
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
    assert_eq!(
        linked_under_home(&machine, RETIRED),
        Some(dotfiles_repository_path().join("claude/agents/retired.md"))
    );
}

const NOTES: &str = "Alice/notes";
const COMMON_SKILLS: &str = ".claude/skills/common";
const RETIRED_SKILLS: &str = ".claude/skills/retired";

fn linking_the_common_skills() -> Vec<Resource> {
    vec![
        repository(NOTES),
        symlink_from_a_declared_repository(NOTES, "plugins/common", COMMON_SKILLS),
    ]
}

fn machine_whose_clone_of_notes_holds_the_common_skills() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.add_own_file(clone_directory_of(NOTES).join("plugins/common"));
    machine
}

#[tokio::test]
async fn a_symlink_sourced_in_a_declared_repository_links_into_that_repositorys_clone() {
    let machine = machine_whose_clone_of_notes_holds_the_common_skills();

    let outcome = applied_declaring(linking_the_common_skills(), &machine).await;

    assert_converged(&outcome);
    assert_eq!(
        linked_under_home(&machine, COMMON_SKILLS),
        Some(clone_directory_of(NOTES).join("plugins/common"))
    );
}

#[tokio::test]
async fn a_symlink_sourced_in_a_repository_already_cloned_is_not_held_back() {
    let machine = machine_whose_clone_of_notes_holds_the_common_skills();
    machine.add_own_file(clone_directory_of(NOTES).join(".git"));

    let change_set = planned(
        &declaring(linking_the_common_skills(), Vec::new()),
        &machine,
    )
    .await;

    assert!(change_set.blocked.is_empty(), "{change_set:?}");
}

#[tokio::test]
async fn a_symlink_whose_repository_holds_nothing_at_its_source_fails_naming_that_repository() {
    let outcome = applied_declaring(linking_the_common_skills(), &FakeMachine::default()).await;

    assert_failed_alone(&outcome);
    let NothingAtTheSource { linked, .. } = only_error_of(&outcome)
        .downcast_ref()
        .expect("a source holding nothing");
    assert_eq!(linked.declared_repository(), Some(&named_repository(NOTES)));
}

#[tokio::test]
async fn applying_removes_a_dead_link_into_a_repository_a_symlink_is_sourced_in() {
    let machine = machine_whose_clone_of_notes_holds_the_common_skills();
    machine.add_own_file(clone_directory_of(NOTES).join(".git"));
    machine.add_link(
        machine.home_directory().join(RETIRED_SKILLS),
        clone_directory_of(NOTES).join("plugins/retired"),
    );

    let outcome = applied_declaring(linking_the_common_skills(), &machine).await;

    assert_converged(&outcome);
    assert_eq!(linked_under_home(&machine, RETIRED_SKILLS), None);
}

#[tokio::test]
async fn a_dead_link_into_a_declared_repository_no_symlink_is_sourced_in_is_left_alone() {
    let machine = machine_whose_clone_of_notes_holds_the_common_skills();
    let into_the_archive = clone_directory_of("Alice/archive").join("plugins/retired");
    machine.add_own_file(clone_directory_of(NOTES).join(".git"));
    machine.add_own_file(clone_directory_of("Alice/archive").join(".git"));
    machine.add_link(
        machine.home_directory().join(RETIRED_SKILLS),
        into_the_archive.clone(),
    );
    let mut declared = linking_the_common_skills();
    declared.push(repository("Alice/archive"));

    applied_declaring(declared, &machine).await;

    assert_eq!(
        linked_under_home(&machine, RETIRED_SKILLS),
        Some(into_the_archive)
    );
}

#[tokio::test]
async fn a_repository_declaring_no_depth_is_cloned_with_its_whole_history() {
    let machine = FakeMachine::default();

    applied_declaring(vec![repository(NOTES)], &machine).await;

    assert!(machine.path_exists(&clone_directory_of(NOTES).join(".git")));
    assert_eq!(
        machine.shallow_clone_depth(&clone_directory_of(NOTES)),
        None
    );
}

#[tokio::test]
async fn a_repository_declaring_a_depth_is_cloned_holding_only_that_much_history() {
    let machine = FakeMachine::default();
    let one_commit = CloneDepth::from(NonZeroU32::MIN);

    applied_declaring(
        vec![Resource::Repository(RepositoryClone {
            repository: named_repository("flutter/flutter"),
            depth: Some(one_commit),
        })],
        &machine,
    )
    .await;

    assert_eq!(
        machine.shallow_clone_depth(&clone_directory_of("flutter/flutter")),
        Some(one_commit)
    );
}

#[tokio::test]
async fn an_application_the_work_configuration_declares_is_installed_as_the_work_account() {
    let machine = FakeMachine::default();
    publish_release(&machine, "Vendor/tooling", "v1.0.0");
    let vendor = named_repository("Vendor/tooling");
    let tooling = Resource::Application(Application::Installer(Installer {
        name: ApplicationName::from("tooling"),
        source: ApplicationSource::GitHubRelease {
            owner: vendor.owner,
            repository: vendor.repository,
            asset: AssetPattern::EndsWith(".zip".to_owned()),
        },
        presence_check: PresenceCheck::CommandOnPath {
            command: "tooling".to_owned(),
        },
    }));

    applied(
        &read_from_alice_and_her_employer(Vec::new(), vec![tooling]),
        &machine,
    )
    .await;

    assert_eq!(
        machine.account_installing(&ApplicationName::from("tooling")),
        Some(Account::try_from("Employer").expect("an account login"))
    );
}

#[tokio::test]
async fn a_server_claude_does_not_hold_yet_is_registered_as_alice_declared_it() {
    let machine = FakeMachine::default();

    let outcome = applied_declaring(vec![claude_registration(serena())], &machine).await;

    assert_converged(&outcome);
    assert_eq!(machine.claude_mcp_server(&serena().name), Some(serena()));
}

fn machine_starting_serena_for_an_ide() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.hold_claude_mcp_server(serena_started_for_an_ide());
    machine
}

#[tokio::test]
async fn a_server_claude_starts_with_other_arguments_is_re_registered_with_the_declared_ones() {
    let machine = machine_starting_serena_for_an_ide();

    let outcome = applied_declaring(vec![claude_registration(serena())], &machine).await;

    assert_converged(&outcome);
    assert_eq!(machine.claude_mcp_server(&serena().name), Some(serena()));
}

#[tokio::test]
async fn a_registration_claude_will_not_add_leaves_the_name_it_was_freed_from_holding_nothing() {
    let machine = machine_starting_serena_for_an_ide();
    machine.refuse_to_add_claude_mcp_server(&serena().name);

    let outcome = applied_declaring(vec![claude_registration(serena())], &machine).await;

    assert_failed_alone(&outcome);
    assert_eq!(machine.claude_mcp_server(&serena().name), None);
    let RegistrationLost { server } = only_error_of(&outcome)
        .downcast_ref()
        .expect("a registration lost");
    assert_eq!(*server, serena().name);
}

#[tokio::test]
async fn a_registration_claude_fails_to_remove_is_left_as_it_was_and_the_run_says_so() {
    let machine = machine_starting_serena_for_an_ide();
    machine.fail_to_remove_claude_mcp_server(&serena().name);

    let outcome = applied_declaring(vec![claude_registration(serena())], &machine).await;

    assert_failed_alone(&outcome);
    assert_eq!(
        machine.claude_mcp_server(&serena().name),
        Some(serena_started_for_an_ide())
    );
    let RegistrationNotRemoved { server } = only_error_of(&outcome)
        .downcast_ref()
        .expect("a registration not removed");
    assert_eq!(*server, serena().name);
}

#[tokio::test]
async fn a_registration_claude_will_not_add_where_it_held_none_is_not_reported_as_losing_one() {
    let machine = FakeMachine::default();
    machine.refuse_to_add_claude_mcp_server(&serena().name);

    let outcome = applied_declaring(vec![claude_registration(serena())], &machine).await;

    assert_failed_alone(&outcome);
    let error = only_error_of(&outcome);
    assert!(
        error.downcast_ref::<RegistrationLost>().is_none(),
        "{error:?}"
    );
}

#[tokio::test]
async fn applying_sets_an_environment_variable_the_machine_did_not_have() {
    let machine = FakeMachine::default();

    applied_declaring(vec![environment_variable("EDITOR", "nvim")], &machine).await;

    assert_eq!(
        machine.environment_variable(&variable_named("EDITOR")),
        Some(VariableValue::from("nvim"))
    );
}

#[tokio::test]
async fn an_environment_change_is_reported_as_reaching_no_process_already_running() {
    let outcome = applied_declaring(
        vec![environment_variable("EDITOR", "nvim")],
        &FakeMachine::default(),
    )
    .await;

    assert_eq!(outcome.work.notices, [Notice::EnvironmentChanged]);
}

fn whatever_its_case(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

fn times_on_alices_search_path(machine: &FakeMachine, directory: &Path) -> usize {
    machine
        .user_search_path()
        .iter()
        .filter(|entry| whatever_its_case(entry) == whatever_its_case(directory))
        .count()
}

#[tokio::test]
async fn applying_puts_a_declared_directory_on_alices_own_search_path() {
    let machine = FakeMachine::default();

    applied_declaring(vec![search_path_entry_under_home("tools/bin")], &machine).await;

    let directory = machine.home_directory().join("tools/bin");
    assert_eq!(times_on_alices_search_path(&machine, &directory), 1);
}

#[tokio::test]
async fn a_directory_the_machine_wide_search_path_carries_is_not_added_to_alices_own() {
    let machine = FakeMachine::default();
    let directory = machine.home_directory().join("tools/bin");
    machine.hold_machine_search_path_entry(directory.clone());

    applied_declaring(vec![search_path_entry_under_home("tools/bin")], &machine).await;

    assert_eq!(times_on_alices_search_path(&machine, &directory), 0);
}

#[tokio::test]
async fn a_directory_inside_a_repository_reaches_the_search_path_as_the_path_of_its_clone() {
    let machine = FakeMachine::default();
    let flutter = named_repository("flutter/flutter");

    applied_declaring(
        vec![search_path_entry(SearchPathDirectory::Repository {
            repository: flutter,
            path: PathBuf::from("bin"),
        })],
        &machine,
    )
    .await;

    let directory = clone_directory_of("flutter/flutter").join("bin");
    assert_eq!(times_on_alices_search_path(&machine, &directory), 1);
}

#[tokio::test]
async fn applying_puts_the_directory_this_program_installs_binaries_into_on_the_search_path() {
    let machine = FakeMachine::default();
    machine.clear_the_search_path();

    applied_declaring(Vec::new(), &machine).await;

    let directory = machine.binaries_directory();
    assert_eq!(times_on_alices_search_path(&machine, &directory), 1);
}

#[tokio::test]
async fn a_directory_the_run_already_carries_is_not_put_on_the_search_path_a_second_time() {
    let machine = FakeMachine::default();
    machine.clear_the_search_path();

    applied_declaring(
        vec![search_path_entry_under_home(".dotfiles_configurator/bin")],
        &machine,
    )
    .await;

    let directory = machine.home_directory().join(".dotfiles_configurator/bin");
    assert_eq!(directory, machine.binaries_directory());
    assert_eq!(times_on_alices_search_path(&machine, &directory), 1);
}

#[tokio::test]
async fn two_declarations_differing_only_in_case_put_one_directory_on_the_search_path() {
    let machine = FakeMachine::default();

    applied_declaring(
        vec![
            search_path_entry_under_home("tools/bin"),
            search_path_entry_under_home("Tools/Bin"),
        ],
        &machine,
    )
    .await;

    let directory = machine.home_directory().join("tools/bin");
    assert_eq!(times_on_alices_search_path(&machine, &directory), 1);
}

fn repositories_root_in_the_manifest_of(machine: &FakeMachine) -> RepositoriesRoot {
    let held = machine
        .machine_manifest()
        .expect("the machine holds a manifest");
    serde_json::from_str::<MachineManifest>(&held)
        .expect("a manifest decodes whole")
        .repositories_root
}

#[tokio::test]
async fn applying_gives_a_machine_with_no_manifest_one_naming_where_it_keeps_its_repositories() {
    let machine = FakeMachine::default();
    machine.forget_the_machine_manifest();

    applied_declaring(Vec::new(), &machine).await;

    assert_eq!(
        repositories_root_in_the_manifest_of(&machine),
        repositories_root()
    );
}

#[tokio::test]
async fn a_machine_without_claude_is_given_its_manifest_all_the_same() {
    let machine = FakeMachine::default();
    machine.forget_the_machine_manifest();
    machine.remove_tool(Tool::Claude);

    applied_declaring(Vec::new(), &machine).await;

    assert_eq!(
        repositories_root_in_the_manifest_of(&machine),
        repositories_root()
    );
}

#[tokio::test]
async fn a_notice_alice_declared_is_reported_by_an_apply_and_not_only_by_a_plan() {
    let declared = DeclaredNotice::from("Sync the Android Studio settings repository");

    let outcome = applied(
        &read_out_of_a_checkout(Vec::new(), Vec::new(), vec![declared.clone()]),
        &FakeMachine::default(),
    )
    .await;

    assert_eq!(outcome.work.notices, [Notice::Declared(declared)]);
}

#[tokio::test]
async fn a_source_named_relative_to_where_alice_runs_links_into_the_checkout_it_names() {
    let machine = FakeMachine::default();
    let checkouts = tempfile::tempdir().expect("a directory to write a checkout into");
    let configurations = write_configurations(
        checkouts.path(),
        &[document_for_every_machine("", GITCONFIG_LINK)],
    );
    let checkout = checkout_around(&configurations);
    machine.add_own_file(checkout.join("gitconfig/.gitconfig"));
    let source = source_named_in(checkout, Path::new("config"));

    let outcome = applied(
        &loaded_for_a_personal_machine(source, &machine).await,
        &machine,
    )
    .await;

    assert_converged(&outcome);
    assert_eq!(
        linked_under_home(&machine, ".gitconfig"),
        Some(checkout.join("gitconfig/.gitconfig"))
    );
}

#[tokio::test]
async fn an_estates_link_already_targeting_its_folder_is_converged() {
    let machine = FakeMachine::default();
    let checkouts = tempfile::tempdir().expect("a directory to write a checkout into");
    let configurations = write_configurations(
        checkouts.path(),
        &[document_for_every_machine(THE_PERSONAL_ESTATE, "")],
    );
    let checkout = checkout_around(&configurations);
    hold_the_personal_estate_in(checkout, &machine);
    machine.add_link(
        machine.home_directory().join(".dotconfig/estates/personal"),
        checkout.join("estates/personal"),
    );
    let source = source_named_in(checkout, Path::new("config"));

    let change_set = planned(
        &loaded_for_a_personal_machine(source, &machine).await,
        &machine,
    )
    .await;

    assert_eq!(
        links_converged_in(&change_set),
        [Path::new(".dotconfig/estates/personal")]
    );
}

#[tokio::test]
async fn a_resource_that_cannot_be_read_leaves_the_machine_reported_as_unconverged() {
    let machine = FakeMachine::default();
    machine.remove_tool(Tool::Winget);

    let outcome = applied_declaring(vec![winget_package("Microsoft.PowerShell")], &machine).await;

    assert_eq!(outcome.left.blocked.len(), 1, "{outcome:?}");
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}
