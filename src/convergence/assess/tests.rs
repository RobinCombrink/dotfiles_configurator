use super::*;
use {
    crate::machine::Exited,
    configuration::{McpScope, McpServerName},
    proptest::prelude::*,
};

fn pinned(version: &str) -> WantedVersion {
    WantedVersion::Declared(CrateVersion::try_from(version).unwrap())
}

#[test]
fn a_cargo_package_installed_at_the_version_declared_is_reported_as_converged() {
    let assessment = assess_installed_version(&pinned("27.1.0"), "27.1.0");

    assert!(
        matches!(assessment, Assessment::Converged),
        "{assessment:?}"
    );
}

#[test]
fn a_cargo_package_installed_at_another_version_than_declared_is_a_change_naming_both_versions() {
    let assessment = assess_installed_version(&pinned("27.1.0"), "27.0.0");

    let Assessment::Drifted(DriftReason::CargoAtAnotherVersion { installed, wanted }) = assessment
    else {
        panic!("{assessment:?}");
    };
    assert_eq!(installed, CrateVersion::try_from("27.0.0").unwrap());
    assert_eq!(wanted, pinned("27.1.0"));
}

#[test]
fn a_cargo_package_declaring_no_version_behind_the_newest_crates_io_publishes_is_a_change_naming_both_versions()
 {
    let newest = WantedVersion::NewestPublished(CrateVersion::try_from("15.1.0").unwrap());

    let assessment = assess_installed_version(&newest, "14.1.1");

    let Assessment::Drifted(DriftReason::CargoAtAnotherVersion { installed, wanted }) = assessment
    else {
        panic!("{assessment:?}");
    };
    assert_eq!(installed, CrateVersion::try_from("14.1.1").unwrap());
    assert_eq!(wanted, newest);
}

#[test]
fn a_crate_listed_at_a_version_that_cannot_be_read_is_unassessable_rather_than_drifted() {
    let assessment = assess_installed_version(&pinned("27.1.0"), "twenty-seven");

    let Assessment::Unassessable(Impediment::ActualStateUnreadable(
        UnreadableReason::CargoListsAnUnreadableVersion { listed },
    )) = assessment
    else {
        panic!("{assessment:?}");
    };
    assert_eq!(listed, "twenty-seven");
}

// 2026-08-02: taken verbatim from `winget list`, narrowed to three packages.
const PACKAGES: &str = concat!(
    "Name                 Id                        Version    Available  Source\n",
    "-----------------------------------------------------------------------------\n",
    "Battle for Wesnoth   Wesnoth.BattleForWesnoth  Unknown    1.18.4     winget\n",
    "Bitwarden            Bitwarden.Bitwarden       2026.3.1   2026.7.0   winget\n",
    "AMD Software         ARP\\Machine\\X64\\AMD Cat   26.7.1                     \n",
);

fn winget_lists_package(listing: &str, id: &str) -> Result<bool, UnreadableReason> {
    winget_row(listing, id).map(|row| row.is_some())
}

#[test]
fn a_package_winget_lists_is_read_at_its_version_and_the_one_winget_offers() {
    assert_eq!(
        winget_row(PACKAGES, "Bitwarden.Bitwarden").unwrap(),
        Some(WingetRow {
            version: "2026.3.1".to_owned(),
            available: Some("2026.7.0".to_owned()),
        })
    );
}

#[test]
fn a_package_winget_offers_nothing_newer_for_is_read_without_an_available_version() {
    assert_eq!(
        winget_row(PACKAGES, "ARP\\Machine\\X64\\AMD Cat").unwrap(),
        Some(WingetRow {
            version: "26.7.1".to_owned(),
            available: None,
        })
    );
}

// 2026-10-06: taken verbatim from `winget upgrade --accept-source-agreements
// --disable-interactivity`, narrowed to two packages and the lines closing the table.
const UPGRADES: &str = concat!(
    "Name                                                         Id                                     Version              Available           Source\n",
    "---------------------------------------------------------------------------------------------------------------------------------------------------\n",
    "Lefthook                                                     evilmartians.lefthook                  2.1.10               2.1.17              winget\n",
    "shfmt                                                        mvdan.shfmt                            3.13.1               3.14.1              winget\n",
    "34 upgrades available.\n",
    "2 package(s) have version numbers that cannot be determined. Use --include-unknown to see all results.\n",
);

#[test]
fn a_package_winget_would_upgrade_is_read_with_the_version_it_offers() {
    assert_eq!(
        winget_row(UPGRADES, "mvdan.shfmt").unwrap(),
        Some(WingetRow {
            version: "3.13.1".to_owned(),
            available: Some("3.14.1".to_owned()),
        })
    );
}

// 2026-12-28: the second table `winget upgrade` prints, as recorded with `--source winget`.
const EXPLICITLY_TARGETED_UPGRADES: &str = concat!(
    "The following packages have an upgrade available, but require explicit targeting for upgrade:\n",
    "Name           Id                   Version Available\n",
    "-------------------------------------------------------\n",
    "Android Studio Google.AndroidStudio 2026.1  2026.2.3.7\n",
);

#[test]
fn a_package_winget_upgrades_only_when_named_is_read_from_the_table_of_its_own() {
    let listing = format!("{UPGRADES}{EXPLICITLY_TARGETED_UPGRADES}");

    assert_eq!(
        winget_row(&listing, "Google.AndroidStudio").unwrap(),
        Some(WingetRow {
            version: "2026.1".to_owned(),
            available: Some("2026.2.3.7".to_owned()),
        })
    );
}

#[test]
fn the_lines_closing_an_upgrade_listing_are_not_read_as_packages() {
    assert_eq!(winget_row(UPGRADES, "jqlang.jq").unwrap(), None);
}

fn declared(version: &str) -> WingetVersion {
    WingetVersion::from(version)
}

#[test]
fn a_package_at_the_version_declared_is_converged() {
    let assessment = assess_winget_version(&declared("2025.1.2.11"), "2025.1.2.11");

    assert!(
        matches!(assessment, Assessment::Converged),
        "{assessment:?}"
    );
}

#[test]
fn a_winget_package_newer_than_the_version_declared_is_a_change_naming_both_versions() {
    let assessment = assess_winget_version(&declared("3.13.1"), "3.14.1");

    let Assessment::Drifted(DriftReason::WingetAtAnotherVersion {
        installed,
        declared: wanted,
    }) = assessment
    else {
        panic!("{assessment:?}");
    };
    assert_eq!(installed, "3.14.1");
    assert_eq!(wanted, declared("3.13.1"));
}

#[test]
fn a_package_winget_knows_no_one_version_of_is_unassessable_rather_than_drifted() {
    let assessment = assess_winget_version(&declared("17.14.41"), "< 17.14.37");

    let Assessment::Unassessable(Impediment::ActualStateUnreadable(
        UnreadableReason::WingetListsNoOneVersion { listed },
    )) = assessment
    else {
        panic!("{assessment:?}");
    };
    assert_eq!(listed, "< 17.14.37");
}

#[test]
fn a_package_winget_does_not_list_is_not_found() {
    assert!(!winget_lists_package(PACKAGES, "Microsoft.PowerShell").unwrap());
}

#[test]
fn an_identifier_holding_spaces_is_read_whole_rather_than_cut_at_the_first_one() {
    assert!(winget_lists_package(PACKAGES, "ARP\\Machine\\X64\\AMD Cat").unwrap());
}

#[test]
fn a_package_named_after_another_packages_identifier_is_not_mistaken_for_it() {
    let listing = concat!(
        "Name                  Id             Version  Available  Source\n",
        "---------------------------------------------------------------\n",
        "Bitwarden.Bitwarden   Some.Other.Id  1.0.0                winget\n",
    );

    assert!(!winget_lists_package(listing, "Bitwarden.Bitwarden").unwrap());
}

#[test]
fn a_name_that_is_not_ascii_does_not_shift_the_column_the_identifier_is_read_from() {
    let listing = concat!(
        "Name          Id                   Version  Available  Source\n",
        "-------------------------------------------------------------\n",
        "Café Münchén  Bitwarden.Bitwarden  1.0.0               winget\n",
    );

    assert!(winget_lists_package(listing, "Bitwarden.Bitwarden").unwrap());
}

#[test]
fn a_listing_that_cut_an_identifier_short_is_refused_rather_than_read_as_an_absent_package() {
    let listing = concat!(
        "Name        Id             Version  Available  Source\n",
        "-----------------------------------------------------\n",
        "Bitwarden   Bitwarden.Bi…  2026.3.1            winget\n",
    );

    let read = winget_lists_package(listing, "Bitwarden.Bitwarden");

    assert!(
        matches!(read, Err(UnreadableReason::WingetCutAnIdShort)),
        "{read:?}"
    );
}

#[test]
fn a_listing_whose_columns_cannot_be_located_is_refused() {
    let read = winget_lists_package("no columns here\n", "Bitwarden.Bitwarden");

    assert!(
        matches!(read, Err(UnreadableReason::WingetListsNoIdColumn)),
        "{read:?}"
    );
}

// 2026-09-13: taken verbatim from `claude mcp get probe-server` against a stdio server
// registered for the measurement, on Claude Code 2.1.270 under Windows 11.
const REGISTERED: &str = concat!(
    "probe-server:\n",
    "  Scope: Local config (private to you in this project)\n",
    "  Status: \u{2718} Failed to connect\n",
    "  Issue: CONNECTION_CLOSED: Connection closed\n",
    "  Type: stdio\n",
    "  Command: my-program\n",
    "  Args: start --port 1234\n",
    "  Environment:\n",
    "    ALPHA=one\n",
    "    BETA=two\n",
    "\n",
    "To remove this server, run: claude mcp remove probe-server -s local\n",
);

fn probe_server() -> ClaudeMcpServer {
    ClaudeMcpServer {
        name: McpServerName::from("probe-server"),
        scope: McpScope::Local,
        command: "my-program".to_owned(),
        arguments: vec!["start".to_owned(), "--port".to_owned(), "1234".to_owned()],
        environment: BTreeMap::from([
            ("ALPHA".to_owned(), "one".to_owned()),
            ("BETA".to_owned(), "two".to_owned()),
        ]),
    }
}

#[test]
fn a_server_claude_holds_as_alice_declared_it_is_reported_as_converged() {
    assert_eq!(first_difference(&probe_server(), REGISTERED).unwrap(), None);
}

#[test]
fn a_registration_running_another_program_drifts_and_names_the_one_it_runs() {
    let declared = ClaudeMcpServer {
        command: "another-program".to_owned(),
        ..probe_server()
    };

    assert_eq!(
        first_difference(&declared, REGISTERED).unwrap(),
        Some(ServerDifference::RunsAnotherCommand(
            "my-program".to_owned()
        ))
    );
}

#[test]
fn a_server_claude_starts_with_other_arguments_is_a_change_naming_the_ones_it_holds() {
    let declared = ClaudeMcpServer {
        arguments: vec!["start".to_owned(), "--port".to_owned(), "9999".to_owned()],
        ..probe_server()
    };

    assert_eq!(
        first_difference(&declared, REGISTERED).unwrap(),
        Some(ServerDifference::OtherArguments(
            "start --port 1234".to_owned()
        ))
    );
}

#[test]
fn a_registration_missing_a_declared_environment_entry_drifts_and_names_the_variable() {
    let mut environment = probe_server().environment;
    environment.insert("GAMMA".to_owned(), "three".to_owned());
    let declared = ClaudeMcpServer {
        environment,
        ..probe_server()
    };

    assert_eq!(
        first_difference(&declared, REGISTERED).unwrap(),
        Some(ServerDifference::EnvironmentUnset {
            key: "GAMMA".to_owned()
        })
    );
}

#[test]
fn a_registration_holding_a_declared_variable_at_another_value_drifts() {
    let mut environment = probe_server().environment;
    environment.insert("ALPHA".to_owned(), "something else".to_owned());
    let declared = ClaudeMcpServer {
        environment,
        ..probe_server()
    };

    assert_eq!(
        first_difference(&declared, REGISTERED).unwrap(),
        Some(ServerDifference::EnvironmentUnset {
            key: "ALPHA".to_owned()
        })
    );
}

#[test]
fn a_registration_reporting_no_arguments_for_a_server_declaring_some_names_that_rather_than_nothing()
 {
    let reported = "probe-server:\n  Type: stdio\n  Command: my-program\n";

    assert_eq!(
        first_difference(&probe_server(), reported).unwrap(),
        Some(ServerDifference::NoArguments)
    );
}

#[test]
fn a_registration_reporting_no_arguments_for_a_server_declaring_none_has_not_drifted() {
    let declared = ClaudeMcpServer {
        arguments: Vec::new(),
        environment: BTreeMap::new(),
        ..probe_server()
    };
    let reported = "probe-server:\n  Type: stdio\n  Command: my-program\n";

    assert_eq!(first_difference(&declared, reported).unwrap(), None);
}

#[test]
fn a_report_naming_no_command_at_all_drifts_rather_than_reading_as_no_command_declared() {
    let reported = "probe-server:\n  Scope: Local config\n  Type: http\n";

    assert_eq!(
        first_difference(&probe_server(), reported).unwrap(),
        Some(ServerDifference::ReportsNoCommand)
    );
}

fn claude_exiting_one_saying(standard_error: &str) -> CommandOutput {
    CommandOutput {
        exited: Exited::Code(1),
        standard_output: String::new(),
        standard_error: standard_error.to_owned(),
    }
}

#[test]
fn a_server_claude_does_not_hold_is_reported_as_a_change() {
    let refusal = "No MCP server named \"probe-server\". Configured servers: serena, github";

    let assessment = claude_refusal(&claude_exiting_one_saying(refusal));

    assert!(
        matches!(assessment, Assessment::Drifted(DriftReason::NoSuchServer)),
        "{assessment:?}"
    );
}

#[test]
fn a_claude_that_failed_for_any_other_reason_is_unassessable_rather_than_drifted() {
    let assessment = claude_refusal(&claude_exiting_one_saying(
        "Invalid API key · Please run /login",
    ));

    let Assessment::Unassessable(Impediment::ActualStateUnreadable(UnreadableReason::ToolFailed {
        tool,
        failure,
    })) = assessment
    else {
        panic!("{assessment:?}");
    };
    assert_eq!(tool, Tool::Claude);
    assert_eq!(
        failure,
        FailedExit {
            exited: Exited::Code(1),
            standard_error: "Invalid API key · Please run /login".to_owned(),
        }
    );
}

// 2026-09-25: taken verbatim from `uv tool list` and `uv tool list --outdated` under uv
// 0.10.12 on Windows 11, with a second tool added to the first.
const UV_TOOLS: &str = concat!(
    "cowsay v6.1\n",
    "- cowsay\n",
    "serena-agent v1.5.3\n",
    "- serena\n",
    "- serena-agent\n",
    "- serena-hooks\n",
);
const UV_OUTDATED_TOOLS: &str = concat!(
    "serena-agent v1.5.3 [latest: 1.7.0]\n",
    "- serena\n",
    "- serena-agent\n",
    "- serena-hooks\n",
);

fn serena() -> UvToolName {
    UvToolName::from("serena-agent")
}

#[test]
fn a_tool_uv_lists_is_read_at_the_version_it_is_installed_at() {
    assert_eq!(
        listed_uv_tool(UV_TOOLS, &serena()).unwrap(),
        Some((UvToolVersion::from("1.5.3"), None))
    );
}

#[test]
fn a_tool_uv_does_not_list_is_not_installed() {
    assert_eq!(
        listed_uv_tool(UV_TOOLS, &UvToolName::from("ruff")).unwrap(),
        None
    );
}

#[test]
fn an_executable_named_after_a_tool_is_not_mistaken_for_the_tool() {
    let listing = "serena-agent v1.5.3\n- serena\n";

    assert_eq!(
        listed_uv_tool(listing, &UvToolName::from("serena")).unwrap(),
        None
    );
}

#[test]
fn a_tool_uv_lists_as_behind_is_read_with_the_newest_version_that_resolves() {
    assert_eq!(
        listed_uv_tool(UV_OUTDATED_TOOLS, &serena()).unwrap(),
        Some((
            UvToolVersion::from("1.5.3"),
            Some(UvToolVersion::from("1.7.0"))
        ))
    );
}

#[test]
fn a_tool_is_found_under_the_name_uv_normalises_it_to() {
    assert!(
        listed_uv_tool(UV_TOOLS, &UvToolName::from("Serena_Agent"))
            .expect("a readable listing")
            .is_some()
    );
}

#[test]
fn a_tool_listed_without_a_version_is_refused_rather_than_read_as_absent() {
    let read = listed_uv_tool("serena-agent\n- serena\n", &serena());

    let Err(UnreadableReason::UvListsNoInstalledVersion { name, line }) = read else {
        panic!("{read:?}");
    };
    assert_eq!(name, serena());
    assert_eq!(line, "serena-agent");
}

#[test]
fn a_tool_listed_as_behind_nothing_it_names_is_refused_rather_than_read_as_current() {
    let read = listed_uv_tool("serena-agent v1.5.3 [latest: ]\n", &serena());

    let Err(UnreadableReason::UvListsAnUnnamedNewerVersion { name, line }) = read else {
        panic!("{read:?}");
    };
    assert_eq!(name, serena());
    assert_eq!(line, "serena-agent v1.5.3 [latest: ]");
}

// 2026-10-07: shaped as `uv tool list --show-version-specifiers` printed `black v24.1.0
// [required: ==24.1.0]` for a pinned tool, under uv 0.10.12 on Windows 11.
const UV_TOOLS_ONE_PINNED: &str = concat!(
    "cowsay v6.1\n",
    "- cowsay\n",
    "serena-agent v1.5.3 [required: ==1.5.3]\n",
    "- serena\n",
);

#[test]
fn a_tool_uv_lists_with_an_exact_requirement_is_pinned() {
    assert!(uv_tool_is_pinned_in(UV_TOOLS_ONE_PINNED, &serena()));
}

#[test]
fn a_tool_uv_lists_without_a_requirement_is_not_pinned() {
    assert!(!uv_tool_is_pinned_in(
        UV_TOOLS_ONE_PINNED,
        &UvToolName::from("cowsay")
    ));
}

#[test]
fn a_pinned_tool_is_still_read_at_the_version_it_is_installed_at() {
    assert_eq!(
        listed_uv_tool(UV_TOOLS_ONE_PINNED, &serena()).unwrap(),
        Some((UvToolVersion::from("1.5.3"), None))
    );
}

// 2026-11-23: taken verbatim from `dotnet tool list --global`, .NET SDK 10.0.102 on Windows 11.
const DOTNET_TOOLS: &str = concat!(
    "Package Id          Version      Commands      \n",
    "-----------------------------------------------\n",
    "csharp-ls           0.28.0       csharp-ls     \n",
    "dotnet-stryker      5.0.0        dotnet-stryker\n",
);

// 2026-11-23: the first rows of `dotnet tool search csharp-ls`, abridged to four columns. .NET SDK
// 10.0.102 on Windows 11.
const DOTNET_SEARCH: &str = concat!(
    "Package ID                    Latest Version      Authors                       Downloads\n",
    "------------------------------------------------------------------------------------------\n",
    "csharp-ls                     0.29.0              Saulius Menkevičius           1778652  \n",
    "csharp-ls-vs                  1.2.5               Zach Christmas (Fork)         4344     \n",
    "csharplspadapter              1.0.2               agasper                       1154     \n",
);

fn dotnet_version(version: &str) -> DotnetToolVersion {
    DotnetToolVersion::try_from(version).unwrap()
}

#[test]
fn a_dotnet_tool_is_read_at_the_version_dotnet_lists_it_installed_at() {
    assert_eq!(
        listed_dotnet_tool(DOTNET_TOOLS, &DotnetToolId::from("dotnet-stryker")).unwrap(),
        Some(dotnet_version("5.0.0"))
    );
}

#[test]
fn a_dotnet_tool_declared_in_another_case_is_read_at_the_version_dotnet_lists() {
    assert_eq!(
        listed_dotnet_tool(DOTNET_TOOLS, &DotnetToolId::from("CSharp-LS")).unwrap(),
        Some(dotnet_version("0.28.0"))
    );
}

#[test]
fn a_dotnet_tool_dotnet_does_not_list_is_not_installed() {
    assert_eq!(
        listed_dotnet_tool(DOTNET_TOOLS, &DotnetToolId::from("dotnet-ef")).unwrap(),
        None
    );
}

#[test]
fn the_newest_version_searched_is_the_one_listed_against_the_exact_package_id() {
    assert_eq!(
        listed_dotnet_tool(DOTNET_SEARCH, &DotnetToolId::from("csharp-ls")).unwrap(),
        Some(dotnet_version("0.29.0"))
    );
}

#[test]
fn a_search_listing_only_ids_holding_the_declared_one_lists_no_version_of_it() {
    assert_eq!(
        listed_dotnet_tool(DOTNET_SEARCH, &DotnetToolId::from("csharp")).unwrap(),
        None
    );
}

#[test]
fn a_search_finding_nothing_lists_no_version() {
    assert_eq!(
        listed_dotnet_tool(
            "Could not find any results.\n",
            &DotnetToolId::from("csharp-ls")
        )
        .unwrap(),
        None
    );
}

#[test]
fn a_dotnet_tool_listed_at_a_version_that_does_not_parse_is_unreadable_rather_than_absent() {
    let listing = concat!(
        "Package Id          Version      Commands\n",
        "-----------------------------------------\n",
        "csharp-ls           preview      csharp-ls\n",
    );

    assert!(
        matches!(
            listed_dotnet_tool(listing, &DotnetToolId::from("csharp-ls")),
            Err(UnreadableReason::DotnetListsAnUnreadableVersion { .. })
        ),
        "{:?}",
        listed_dotnet_tool(listing, &DotnetToolId::from("csharp-ls"))
    );
}

fn a_mutation_of(transcript: &'static str) -> impl Strategy<Value = String> {
    let length = transcript.chars().count();
    (0..=length, 0..=length, any::<String>()).prop_map(move |(first, cut, inserted)| {
        transcript
            .chars()
            .take(first)
            .chain(inserted.chars())
            .chain(transcript.chars().skip(first + cut))
            .collect()
    })
}

fn any_text_or_a_mutation_of(transcript: &'static str) -> impl Strategy<Value = String> {
    prop_oneof![any::<String>(), a_mutation_of(transcript)]
}

fn a_line_naming_no_version() -> impl Strategy<Value = String> {
    "[a-z]{1,20}"
}

const BITWARDEN: &str = "Bitwarden.Bitwarden";

proptest! {
    #[test]
    fn any_text_from_winget_is_read_or_refused(listing in any_text_or_a_mutation_of(UPGRADES)) {
        let _answered = winget_row(&listing, "mvdan.shfmt");
    }

    #[test]
    fn any_text_from_uv_is_read_or_refused(listing in any_text_or_a_mutation_of(UV_OUTDATED_TOOLS)) {
        let _answered = listed_uv_tool(&listing, &serena());
    }

    #[test]
    fn any_text_from_dotnet_is_read_or_refused(listing in any_text_or_a_mutation_of(DOTNET_TOOLS)) {
        let _answered = listed_dotnet_tool(&listing, &DotnetToolId::from("csharp-ls"));
    }

    #[test]
    fn any_report_from_claude_is_compared(reported in any_text_or_a_mutation_of(REGISTERED)) {
        let _compared = first_difference(&probe_server(), &reported);
    }

    #[test]
    fn a_report_that_lost_the_name_of_its_server_is_refused(damage in "[a-z ]{0,20}") {
        let reported = REGISTERED.replace("probe-server:", &damage);

        let compared = first_difference(&probe_server(), &reported);

        prop_assert!(
            matches!(&compared, Err(UnreadableReason::ClaudeReportsNoServerNamed(name)) if *name == probe_server().name),
            "{:?}",
            compared
        );
    }

    #[test]
    fn a_winget_listing_with_an_id_cut_short_anywhere_is_refused(
        kept in 1..BITWARDEN.len(),
        sought in "[A-Z][a-z]{1,8}\\.[A-Z][a-z]{1,8}",
    ) {
        let cut = format!("{}…", &BITWARDEN[..kept]);
        let listing = PACKAGES.replace(
            &format!("  {BITWARDEN}"),
            &format!("  {cut:<width$}", width = BITWARDEN.len()),
        );

        let read = winget_row(&listing, &sought);

        prop_assert!(matches!(read, Err(UnreadableReason::WingetCutAnIdShort)), "{:?}", read);
    }

    #[test]
    fn a_winget_listing_with_either_heading_damaged_is_refused(
        damaged_table in 0..2_usize,
        word in prop::sample::select(vec!["Name", "Id", "Version"]),
        damage in "[a-z]{1,7}",
    ) {
        let tables = [UPGRADES, EXPLICITLY_TARGETED_UPGRADES];
        let listing: String = tables
            .iter()
            .enumerate()
            .map(|(position, table)| match position == damaged_table {
                true => table.replacen(word, &format!("{damage:<width$}", width = word.len()), 1),
                false => (*table).to_owned(),
            })
            .collect();

        let read = winget_row(&listing, "Google.AndroidStudio");

        prop_assert!(matches!(read, Err(UnreadableReason::WingetListsNoIdColumn)), "{:?}", read);
    }

    #[test]
    fn a_uv_listing_whose_tool_lost_its_line_is_refused(damage in a_line_naming_no_version()) {
        let listing = UV_TOOLS.replace("serena-agent v1.5.3", &damage);

        let read = listed_uv_tool(&listing, &serena());

        prop_assert!(
            matches!(&read, Err(UnreadableReason::ListsAnUnreadableLine { line, .. }) if *line == damage),
            "{:?}",
            read
        );
    }

    #[test]
    fn a_dotnet_listing_whose_tool_lost_its_row_is_refused(damage in a_line_naming_no_version()) {
        let listing = DOTNET_TOOLS.replace("csharp-ls           0.28.0       csharp-ls     ", &damage);

        let read = listed_dotnet_tool(&listing, &DotnetToolId::from("csharp-ls"));

        prop_assert!(
            matches!(&read, Err(UnreadableReason::ListsAnUnreadableLine { line, .. }) if *line == damage),
            "{:?}",
            read
        );
    }
}

#[test]
fn a_dotnet_listing_that_lost_the_rule_above_its_rows_is_refused() {
    let listing = DOTNET_TOOLS.replace('-', " ");

    let read = listed_dotnet_tool(&listing, &DotnetToolId::from("dotnet-ef"));

    assert!(
        matches!(read, Err(UnreadableReason::ListsAnUnreadableLine { .. })),
        "{read:?}"
    );
}
