use super::*;
use anyhow::bail;

fn said_on_standard_error(standard_error: &str) -> CommandOutput {
    CommandOutput {
        exited: Exited::Code(2),
        standard_output: String::new(),
        standard_error: standard_error.to_owned(),
    }
}

#[test]
fn a_uv_tool_declaring_no_interpreter_leaves_the_choice_of_one_to_uv() {
    let installing = UvCommand::Install {
        name: UvToolName::from("serena-agent"),
        python: None,
        version: PackageCurrency::Latest,
    };

    assert_eq!(
        installing.command_line().arguments,
        vec!["tool", "install", "serena-agent"]
    );
}

#[test]
fn a_uv_tool_kept_at_one_version_is_installed_at_exactly_that_version() {
    let installing = UvCommand::Install {
        name: UvToolName::from("serena-agent"),
        python: None,
        version: PackageCurrency::Exactly(UvToolVersion::from("1.5.3")),
    };

    assert_eq!(
        installing.command_line().arguments,
        vec!["tool", "install", "serena-agent==1.5.3"]
    );
}

fn reinstalling_serena_at_latest() -> UvCommand {
    UvCommand::ReinstallAtLatest {
        name: UvToolName::from("serena-agent"),
        python: Some(PythonInterpreter::from("3.13")),
    }
}

#[test]
fn a_pinned_uv_tool_is_reinstalled_at_the_latest_with_its_declared_interpreter() {
    assert_eq!(
        reinstalling_serena_at_latest().command_line().arguments,
        vec!["tool", "install", "--python", "3.13", "serena-agent@latest"]
    );
}

#[test]
fn a_reinstall_refused_over_a_running_launcher_is_held() {
    let output = said_on_standard_error(
        "error: failed to remove directory `C:\\t\\uvprobe\\tools\\serena-agent\\Scripts`: \
         Access is denied. (os error 5)\n",
    );

    let Some(Refusal::Stopped(UvObstacle::EnvironmentInUse(reported))) =
        reinstalling_serena_at_latest().refusal(&output)
    else {
        panic!("expected the reinstall to be held as in use");
    };
    assert!(reported.contains("Scripts"), "{reported}");
}

#[test]
fn a_reinstall_failing_for_any_other_reason_is_not_held() {
    let output = said_on_standard_error("error: Failed to fetch the index (os error 10061)\n");

    assert_eq!(reinstalling_serena_at_latest().refusal(&output), None);
}

fn upgrading_serena() -> UvCommand {
    UvCommand::Upgrade {
        name: UvToolName::from("serena-agent"),
    }
}

// 2026-09-25: taken verbatim from `uv tool upgrade serena-agent` with the tool's launcher
// running, under uv 0.10.12 on Windows 11.
const UV_REFUSED_A_RUNNING_LAUNCHER: &str = concat!(
    "error: Failed to upgrade serena-agent\n",
    "  Caused by: Failed to install entrypoint\n",
    "  Caused by: failed to copy file from ",
    "C:\\t\\uvprobe\\tools\\serena-agent\\Scripts\\serena.exe to ",
    "C:/t/uvprobe/bin\\serena.exe: The process cannot access the file because it is being ",
    "used by another process. (os error 32)\n",
);

#[test]
fn a_copy_refused_over_a_running_launcher_names_both_the_copy_and_what_it_would_replace() {
    assert_eq!(
        upgrading_serena().refusal(&said_on_standard_error(UV_REFUSED_A_RUNNING_LAUNCHER)),
        Some(Refusal::StoppedUnlessAlreadyCopied {
            copy: RefusedCopy {
                source: PathBuf::from("C:\\t\\uvprobe\\tools\\serena-agent\\Scripts\\serena.exe"),
                destination: PathBuf::from("C:/t/uvprobe/bin\\serena.exe"),
            },
            obstacle: UvObstacle::LauncherRunning(PathBuf::from("C:/t/uvprobe/bin\\serena.exe")),
        })
    );
}

#[test]
fn a_copy_refused_for_any_other_reason_is_not_read_as_a_running_launcher() {
    let output = said_on_standard_error(
        "  Caused by: failed to copy file from C:\\env\\serena.exe to C:\\bin\\serena.exe: \
         Access is denied. (os error 5)\n",
    );

    assert_eq!(upgrading_serena().refusal(&output), None);
}

fn shfmt() -> WingetPackageId {
    WingetPackageId::from("mvdan.shfmt")
}

#[test]
fn a_winget_package_kept_at_the_latest_is_installed_at_whatever_winget_offers() {
    let arguments = WingetCommand::Install {
        id: shfmt(),
        version: PackageCurrency::Latest,
    }
    .command_line()
    .arguments;

    assert!(
        !arguments.contains(&"--version".to_owned()),
        "{arguments:?}"
    );
}

#[test]
fn a_winget_package_kept_at_one_version_is_installed_over_whatever_version_it_is_at() {
    let arguments = WingetCommand::Install {
        id: shfmt(),
        version: PackageCurrency::Exactly(WingetVersion::from("3.13.1")),
    }
    .command_line()
    .arguments;

    assert_eq!(
        arguments,
        vec![
            "install",
            "--exact",
            "--id",
            "mvdan.shfmt",
            "--version",
            "3.13.1",
            "--force",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ]
    );
}

fn winget_said(code: u32, standard_output: &str) -> CommandOutput {
    CommandOutput {
        exited: Exited::Code(code.cast_signed()),
        standard_output: standard_output.to_owned(),
        standard_error: String::new(),
    }
}

fn upgrading_shfmt() -> WingetCommand {
    WingetCommand::Upgrade { id: shfmt() }
}

// 2026-10-06: taken verbatim from `winget upgrade --id mvdan.shfmt --exact --silent
// --disable-interactivity --accept-package-agreements` with shfmt.exe running, under winget
// v1.29.380 on Windows 11, with the progress lines left out.
const WINGET_REFUSED_A_RUNNING_PORTABLE: &str = concat!(
    "Found shfmt [mvdan.shfmt] Version 3.14.1\n",
    "This application is licensed to you by its owner.\n",
    "Microsoft is not responsible for, nor does it grant any licenses to, third-party packages.\n",
    "Downloading https://github.com/mvdan/sh/releases/download/v3.14.1/shfmt_v3.14.1_windows_amd64.exe\n",
    "Successfully verified installer hash\n",
    "Starting package install...\n",
    "An unexpected error occurred while executing the command: \n",
    "remove: Access is denied.: \"C:\\Users\\Alice\\AppData\\Local\\Microsoft\\WinGet\\Packages\\mvdan.shfmt_Microsoft.Winget.Source_8wekyb3d8bbwe\\shfmt.exe\"\n",
    "Installer failed with exit code: 0x8a150003 : Executing command failed\n",
);

#[test]
fn an_upgrade_refused_over_a_running_portable_package_is_held_naming_the_file() {
    let held =
        upgrading_shfmt().refusal(&winget_said(0x8A15_0052, WINGET_REFUSED_A_RUNNING_PORTABLE));

    let Some(Refusal::Stopped(WingetObstacle::InUse(reported))) = held else {
        panic!("expected the upgrade to be held as in use, got {held:?}");
    };
    assert!(reported.contains("shfmt.exe"), "{reported}");
}

#[test]
fn an_upgrade_winget_reports_as_blocked_by_a_running_application_is_held() {
    let held = upgrading_shfmt().refusal(&winget_said(
        0x8A15_0101,
        "Application is currently running. Exit the application then try again.\n",
    ));

    assert_eq!(
        held,
        Some(Refusal::Stopped(WingetObstacle::InUse(
            "winget exited with 0x8A150101: Application is currently running. Exit the \
             application then try again."
                .to_owned()
        )))
    );
}

#[test]
fn an_upgrade_winget_refuses_because_the_publisher_upgrades_the_package_is_held() {
    let held = upgrading_shfmt().refusal(&winget_said(
        1,
        "The package cannot be upgraded using WinGet\n",
    ));

    assert_eq!(
        held,
        Some(Refusal::Stopped(WingetObstacle::UpgradedByItsPublisher))
    );
}

#[test]
fn a_portable_install_failing_for_any_reason_but_a_denied_file_is_not_held() {
    let held = upgrading_shfmt().refusal(&winget_said(
        0x8A15_0052,
        "Installer hash does not match; this cannot be overridden when running as admin\n",
    ));

    assert_eq!(held, None);
}

#[test]
fn a_winget_package_behind_the_latest_is_upgraded_silently_and_without_prompting() {
    assert_eq!(
        WingetCommand::Upgrade { id: shfmt() }
            .command_line()
            .arguments,
        vec![
            "upgrade",
            "--id",
            "mvdan.shfmt",
            "--exact",
            "--silent",
            "--disable-interactivity",
            "--accept-package-agreements",
        ]
    );
}

#[test]
fn a_flutter_release_is_installed_with_its_setup_and_made_global_by_its_number() {
    let version = FlutterVersion::try_from("3.50.4").unwrap();
    let asked = |command: FvmCommand| command.command_line().to_string();

    assert_eq!(
        asked(FvmCommand::Install {
            version: version.clone()
        }),
        "fvm install 3.50.4 --setup"
    );
    assert_eq!(
        asked(FvmCommand::MakeGlobal { version }),
        "fvm global 3.50.4"
    );
}

fn installing_coderabbit_findings(reference: &str) -> DartInstall {
    DartInstall {
        package: DartPackage {
            name: configuration::DartPackageName::from("coderabbit_findings"),
            source: DartSource::Git {
                url: configuration::GitRemoteUrl::from("https://github.com/Alice/dotfiles.git"),
                path: configuration::RepositorySubdirectory::from("tools/coderabbit-findings"),
                reference: configuration::DartReference::from(reference),
            },
        },
    }
}

#[test]
fn a_dart_package_is_installed_from_its_repository_directory_and_reference_over_any_earlier() {
    assert_eq!(
        installing_coderabbit_findings("main")
            .command_line()
            .arguments,
        vec![
            "install",
            "coderabbit_findings@{git: {url: 'https://github.com/Alice/dotfiles.git', path: \
             'tools/coderabbit-findings', ref: 'main'}}",
            "--overwrite",
        ]
    );
}

// 2026-12-31: `dart install` refused `ref: 1.0` with "The 'ref' field of the description must be a
// string." and went on to clone with `ref: '1.0'`. Windows 11.
#[test]
fn a_dart_reference_yaml_would_read_as_something_else_is_handed_over_as_text() {
    for (reference, written) in [("1.0", "ref: '1.0'}"), ("it's", "ref: 'it''s'}")] {
        let descriptor = installing_coderabbit_findings(reference)
            .command_line()
            .arguments
            .remove(1);

        assert!(descriptor.contains(written), "{descriptor}");
    }
}

#[test]
fn a_dart_install_never_waits_on_a_credential_prompt() {
    assert_eq!(
        installing_coderabbit_findings("main")
            .command_line()
            .environment,
        vec![("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned())]
    );
}

// 2026-10-07: taken verbatim from `dart install dhttpd --overwrite` with dhttpd.exe running,
// under Dart 3.11.1 on Windows 11.
const DART_REFUSED_A_RUNNING_BUNDLE: &str = concat!(
    "Generated: c:\\users\\alice\\appdata\\local\\temp\\3fc21ebb\\build\\bundle\\bin\\dhttpd.exe\n",
    "Uninstalling C:\\Users\\Alice\\AppData\\Local\\Dart\\install\\app-bundles\\dhttpd\\hosted\\4.3.0\\.\n",
    "Deleting C:\\Users\\Alice\\AppData\\Local\\Dart\\install\\bin\\dhttpd.bat\n",
    "Deleting C:\\Users\\Alice\\AppData\\Local\\Dart\\install\\app-bundles\\dhttpd\\hosted\\4.3.0\\\n",
);

#[test]
fn a_dart_install_refused_by_a_running_executable_is_held_in_dart_words() {
    let output = CommandOutput {
        exited: Exited::Code(255),
        standard_output: DART_REFUSED_A_RUNNING_BUNDLE.to_owned(),
        standard_error: "Deletion failed. The application might be in use.\n".to_owned(),
    };

    assert_eq!(
        installing_coderabbit_findings("main").refusal(&output),
        Some(Refusal::Stopped(DartBundleInUse {
            reported: "Deletion failed. The application might be in use.".to_owned()
        }))
    );
}

#[test]
fn a_dart_install_failing_for_any_other_reason_is_not_held() {
    let output = CommandOutput {
        exited: Exited::Code(65),
        standard_output: String::new(),
        standard_error: "Could not find a file named \"pubspec.yaml\"\n".to_owned(),
    };

    assert_eq!(
        installing_coderabbit_findings("main").refusal(&output),
        None
    );
}

fn uv_refusing_to_copy_over_a_running_launcher() -> CommandOutput {
    said_on_standard_error(
        "error: failed to copy file from environment.exe to launcher.exe: The process cannot \
         access the file because it is being used by another process. (os error 32)",
    )
}

#[test]
fn a_write_that_succeeded_is_placed_without_looking_at_any_copy() {
    let placement = upgrading_serena()
        .placement(&winget_said(0, ""), |copy| panic!("{copy:?} was refused"))
        .unwrap();

    assert_eq!(placement, Placement::Placed);
}

#[test]
fn a_running_launcher_already_holding_what_would_be_copied_over_it_counts_as_placed() {
    let placement = upgrading_serena()
        .placement(&uv_refusing_to_copy_over_a_running_launcher(), |_| Ok(true))
        .unwrap();

    assert_eq!(placement, Placement::Placed);
}

#[test]
fn a_running_launcher_differing_from_what_would_be_copied_over_it_is_held() {
    let placement = upgrading_serena()
        .placement(&uv_refusing_to_copy_over_a_running_launcher(), |_| {
            Ok(false)
        })
        .unwrap();

    assert_eq!(
        placement,
        Placement::Stopped(UvObstacle::LauncherRunning(PathBuf::from("launcher.exe")))
    );
}

#[test]
fn a_running_launcher_that_cannot_be_compared_is_a_failure_rather_than_held() {
    let placement = upgrading_serena()
        .placement(&uv_refusing_to_copy_over_a_running_launcher(), |_| {
            bail!("the launcher cannot be read")
        });

    assert_eq!(
        placement.unwrap_err().to_string(),
        "the launcher cannot be read"
    );
}

#[test]
fn a_write_its_tool_reports_as_blocked_by_a_running_program_is_held() {
    let upgrading = WingetCommand::Upgrade {
        id: WingetPackageId::from("mvdan.shfmt"),
    };
    let in_use = winget_said(0x8A15_0101, "in use");

    let placement = upgrading
        .placement(&in_use, |copy| panic!("{copy:?} was refused"))
        .unwrap();

    assert!(
        matches!(placement, Placement::Stopped(WingetObstacle::InUse(_))),
        "{placement:?}"
    );
}

#[test]
fn a_write_failing_for_any_other_reason_is_a_failure_telling_what_the_tool_said() {
    let failure = upgrading_serena()
        .placement(
            &said_on_standard_error("error: no route to the index"),
            |copy| panic!("{copy:?} was refused"),
        )
        .unwrap_err()
        .to_string();

    assert!(failure.contains("no route to the index"), "{failure}");
}
