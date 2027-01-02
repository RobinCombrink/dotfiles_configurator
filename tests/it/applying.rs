use {
    crate::{
        declarations::{
            A_NEWER_CONFIGURATOR, EARLIER_WORKSPACE_REVISION, HELD_BEFORE, HELD_NOW, Reporting,
            UNKNOWN_REVISION, WORKSPACE_REVISION, building_the_dotfiles_workspace, cargo_package,
            cargo_package_at, coderabbit_findings, commit, crate_version, declared_application,
            declaring, dotfiles_repository, dotnet_tool, dotnet_tool_at, dotnet_version, enacted,
            hold_a_binary_an_earlier_build_left, hold_a_binary_built_from, hold_cargos_record_of,
            hold_the_workspace, linked_under_home, machine_with_the_workspace_cloned, package,
            planned, publish_release, read_out_of_the_dotfiles_repository, released_binary,
            symlink_from_the_dotfiles_repository, uv_tool, uv_tool_at, winget_package,
            winget_package_at, workspace_at,
        },
        fake_machine::{
            CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED, CargoCommand, FakeMachine,
            LauncherCopy, dotfiles_repository_path,
        },
    },
    configuration::{
        ApplicationName, CargoPackage, CargoSource, CargoWorkspace, CloneDepth, Command,
        GitHubRepository, Notice, Package, PackageCurrency, PythonInterpreter, Resource, Shell,
        Tool, UvToolName, UvToolPackage, UvToolVersion, Version, WingetPackageId, WingetVersion,
    },
    dotfiles_configurator::{
        confirmation::Operator,
        convergence::{
            ApplyOutcome, Enactment,
            apply::{FailureReason, apply},
        },
        currency::SelfReplacement,
        desired_state::DesiredState,
        ending::Convergence,
        machine::{CommandOutput, Exited, ReadMachine, dart_reading::DartReading},
        prerequisite::SigningIn,
        reporting::RunKind,
    },
    git_names::Commit,
    std::{num::NonZeroU32, path::PathBuf},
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

fn failures_said(outcome: &ApplyOutcome) -> String {
    outcome
        .work
        .failed
        .iter()
        .map(|failure| match &failure.reason {
            FailureReason::Error(error) => format!("{error:#}"),
            FailureReason::Refused(refusal) => panic!("{refusal:?}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn neovim() -> ApplicationName {
    ApplicationName::from("Neovim")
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

    let said = failures_said(&outcome);
    assert!(said.contains("3.18.0"), "{said}");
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

const RIPGREP: &str = "BurntSushi/ripgrep";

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

    applied_declaring(vec![declared_application("Broken")], &machine).await;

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

const SERENA: &str = "serena-agent";

fn serena_agent() -> UvToolName {
    SERENA.to_owned().into()
}

fn uv_version(version: &str) -> UvToolVersion {
    version.to_owned().into()
}

fn serena_resolving_to_1_7_0() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.publish_uv_tool(&serena_agent(), &uv_version("1.7.0"));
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
    let said = failures_said(&outcome);
    assert!(said.contains("could not find `stop-gate`"), "{said}");
}

fn shfmt() -> WingetPackageId {
    "mvdan.shfmt".into()
}

fn winget_version(version: &str) -> WingetVersion {
    version.into()
}

fn shfmt_behind_what_winget_offers() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.install_winget_package_at(&shfmt(), &winget_version("3.13.1"));
    machine.offer_winget_upgrade(&shfmt(), &winget_version("3.14.1"));
    machine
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

    let outcome = applied_declaring(vec![winget_package("mvdan.shfmt")], &machine).await;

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

    let outcome =
        applied_declaring(vec![winget_package_at("mvdan.shfmt", "3.13.1")], &machine).await;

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

    let outcome =
        applied_declaring(vec![winget_package_at("mvdan.shfmt", "3.13.1")], &machine).await;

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

    let outcome = applied_declaring(vec![winget_package("mvdan.shfmt")], &machine).await;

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

    let outcome = applied_declaring(vec![winget_package("mvdan.shfmt")], &machine).await;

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

    let outcome = applied_declaring(vec![winget_package("mvdan.shfmt")], &machine).await;

    assert_failed_alone(&outcome);
}

fn machine_running_what_dart_installs() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.hold_user_search_path_entry(machine.dart_locations().binaries());
    machine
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

async fn refused_applying(desired_state: &DesiredState, machine: &FakeMachine) -> (String, String) {
    let reporting = Reporting::opening(RunKind::Apply);
    let refusal = run_reported_to(
        &reporting,
        desired_state,
        machine,
        SelfReplacement::Available,
    )
    .await
    .expect_err("a run that could not read every repository");
    (format!("{refusal:#}"), reporting.logged())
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

    let (refusal, logged) = refused_applying(
        &from_the_dotfiles_repository_with_its_workspace(Vec::new()),
        &machine,
    )
    .await;

    assert!(
        refusal.contains("Alice/dotfiles") && refusal.contains("could not be read"),
        "{refusal}"
    );
    assert!(!refusal.contains("Nothing was applied"), "{refusal}");
    assert!(logged.contains("1 converged, 0 failed"), "{logged}");
}

#[tokio::test]
async fn a_run_that_cannot_read_a_repository_before_it_changes_anything_says_nothing_was_applied() {
    let machine = machine_with_the_workspace_cloned(&[]);
    machine.make_workspaces_unreadable();

    let (refusal, _) =
        refused_applying(&building_the_dotfiles_workspace(Vec::new()), &machine).await;

    assert!(
        refusal.contains("Alice/dotfiles") && refusal.contains("could not be read"),
        "{refusal}"
    );
    assert!(refusal.contains("Nothing was applied"), "{refusal}");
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

fn machine_with_stop_gate_installed() -> FakeMachine {
    let machine = machine_with_the_workspace_cloned(&["stop-gate"]);
    hold_a_binary_built_from(&machine, "stop-gate", WORKSPACE_REVISION);
    machine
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
        Notice::UnattributedBinary {
            binary,
            commit: named,
            ..
        },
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
        args: vec!["refresh-completions".to_owned()],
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
async fn a_resource_that_cannot_be_read_leaves_the_machine_reported_as_unconverged() {
    let machine = FakeMachine::default();
    machine.remove_tool(Tool::Winget);

    let outcome = applied_declaring(vec![winget_package("Microsoft.PowerShell")], &machine).await;

    assert_eq!(outcome.left.blocked.len(), 1, "{outcome:?}");
    assert_eq!(outcome.convergence(), Convergence::Unconverged);
}
