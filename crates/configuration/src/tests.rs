use {super::*, std::path::PathBuf};

fn configuration_json(version: &str, body: &str) -> String {
    format!(
        r#"{{ "version": "{version}", "applies_to": {{}},
               {body} }}"#
    )
}

fn parse(body: &str) -> Result<Configuration, Unreadable> {
    parse_configuration(
        &configuration_json(&BUILD_GENERATION.to_string(), body),
        &ConfigurationName::from("the test configuration"),
    )
    .map(|reading| reading.configuration)
}

fn refusal_of(body: &str) -> String {
    parse(body)
        .expect_err("a configuration this build refuses")
        .to_string()
}

#[test]
fn a_configuration_stating_a_generation_beyond_this_build_is_a_fault_in_the_build() {
    let newer = configuration_json(
        &BUILD_GENERATION.stepped_by(1).to_string(),
        r#""resources": []"#,
    );

    let error = parse_configuration(
        &newer,
        &ConfigurationName::from("everywhere.dotconfig.json"),
    )
    .unwrap_err();

    let Unreadable::TooNew { required, .. } = error else {
        panic!("expected the refusal to name the build as the fault, got: {error}");
    };
    assert_eq!(required, BUILD_GENERATION.stepped_by(1));
}

#[test]
fn a_version_written_as_a_bare_number_is_refused_as_unquoted_rather_than_absent() {
    let unquoted = format!(
        r#"{{ "version": {BUILD_GENERATION}, "applies_to": {{}},
               "resources": [] }}"#
    );

    let error = parse_configuration(
        &unquoted,
        &ConfigurationName::from("everywhere.dotconfig.json"),
    )
    .unwrap_err();

    let message = error.to_string();
    assert!(
        message.contains("quoted") && !message.contains("declares no version"),
        "expected the message to say the version must be quoted, got: {message}"
    );
}

#[test]
fn a_configuration_declaring_no_version_at_all_is_rejected() {
    let versionless = r#"{ "applies_to": {}, "resources": [] }"#;

    let error = parse_configuration(
        versionless,
        &ConfigurationName::from("everywhere.dotconfig.json"),
    )
    .unwrap_err();

    assert!(error.to_string().contains("declares no version"));
}

#[test]
fn a_configuration_whose_version_is_not_a_generation_is_refused_by_version() {
    let refusal = parse_configuration(
        &configuration_json("0.1.0", r#""resources": []"#),
        &ConfigurationName::from("everywhere.dotconfig.json"),
    )
    .expect_err("a configuration stating no generation")
    .to_string();

    assert!(
        refusal.contains("0.1.0") && refusal.contains(&format!("generation {BUILD_GENERATION}")),
        "{refusal}"
    );
}

#[test]
fn a_configuration_stating_the_generation_below_this_build_is_read() {
    let reading = parse_configuration(
        &configuration_json(
            &OLDEST_READABLE_GENERATION.to_string(),
            r#""resources": [{
                "kind": "symlink", "source_path": "gitconfig/.gitconfig",
                "link_path": ".gitconfig"
            }]"#,
        ),
        &ConfigurationName::from("everywhere.dotconfig.json"),
    )
    .expect("a configuration one generation back");

    assert_eq!(
        reading.configuration.resources,
        [Resource::Symlink(Symlink {
            source: LinkSource::DotfilesRepository(PathBuf::from("gitconfig/.gitconfig")),
            link_path: PathBuf::from(".gitconfig"),
        })]
    );
}

#[test]
fn a_configuration_declaring_no_machines_it_is_for_is_refused() {
    let refusal = parse_configuration(
        &format!(r#"{{ "version": "{BUILD_GENERATION}", "resources": [] }}"#),
        &ConfigurationName::from("everywhere.dotconfig.json"),
    )
    .expect_err("a configuration for no machine it names")
    .to_string();

    assert!(refusal.contains("applies_to"), "{refusal}");
}

fn at_generation(stated: &str) -> Result<Reading, Unreadable> {
    let mut document =
        a_configuration_of_every_shape(Generation::try_from(stated).expect("a generation"));
    document["workspaces"] =
        serde_json::json!([{ "repository": { "owner": "Alice", "repository": "notes" } }]);
    parse_configuration(
        &document.to_string(),
        &ConfigurationName::from("personal.dotconfig.json"),
    )
}

#[test]
fn a_generation_16_document_still_reads_and_a_generation_15_one_does_not() {
    let outgoing = at_generation("16").expect("a generation-16 document");
    let refusal = at_generation("15").expect_err("a generation-15 document");

    assert_eq!(
        outgoing.configuration,
        at_generation("17")
            .expect("a generation-17 document")
            .configuration
    );
    assert_eq!(outgoing.configuration.version.to_string(), "17");
    assert_eq!(
        outgoing.configuration.workspaces,
        vec![CargoWorkspace::from(alices_notes())]
    );
    let Unreadable::TooOld {
        oldest_readable, ..
    } = &refusal
    else {
        panic!("expected the refusal to call the document too old, got: {refusal}");
    };
    assert_eq!(oldest_readable.to_string(), "16");
    assert!(refusal.to_string().contains("generation 16"), "{refusal}");
}

#[test]
fn what_generation_17_added_to_a_workspace_is_refused_in_a_generation_16_document() {
    for (workspace, added) in [
        (
            r#"{ "repository": "configuration_source" }"#,
            "\"configuration_source\"",
        ),
        (
            r#"{ "repository": { "owner": "Alice", "repository": "notes" }, "profile": "cloud" }"#,
            "`profile`",
        ),
    ] {
        let refusal = parse_configuration(
            &configuration_json(
                &OLDEST_READABLE_GENERATION.to_string(),
                &format!(r#""workspaces": [{workspace}]"#),
            ),
            &ConfigurationName::from("personal.dotconfig.json"),
        )
        .expect_err("a document holding what its generation never had");

        let told = format!("{refusal:#}");
        assert!(
            told.contains("workspaces[0]") && told.contains(added),
            "{told}"
        );
    }
}

#[test]
fn a_configuration_of_this_generation_naming_an_account_is_refused_naming_the_key() {
    let refusal = format!(
        "{:#}",
        parse(r#""github_account": "Alice", "resources": []"#).unwrap_err()
    );

    assert!(refusal.contains("`github_account`"), "{refusal}");
}

fn a_configuration_of_every_shape(generation: Generation) -> serde_json::Value {
    let notes = serde_json::json!({ "owner": "Alice", "repository": "notes" });
    let workspaces = match generation == BUILD_GENERATION {
        true => serde_json::json!([
            { "repository": notes },
            { "repository": "configuration_source", "profile": "cloud" },
        ]),
        false => serde_json::json!([{ "repository": notes }]),
    };
    let on_the_path = serde_json::json!({ "check": "command_on_path", "command": "wsl" });
    serde_json::json!({
        "version": generation.to_string(),
        "applies_to": { "class": "personal" },
        "estate": { "name": "personal", "folder": "estates/personal" },
        "workspaces": workspaces,
        "resources": [
            { "kind": "repository", "owner": "Alice", "repository": "notes", "depth": 1 },
            { "kind": "application", "shape": "installer", "name": "Docker Desktop",
              "source": { "source": "uri", "uri": "https://example.invalid/docker.exe",
                          "installer_file_name": "docker.exe" },
              "presence_check": { "check": "path_exists", "paths": ["Programs/Docker"] } },
            { "kind": "application", "shape": "installer", "name": "Notes",
              "source": { "source": "git_hub_release", "owner": "Alice", "repository": "notes",
                          "asset": { "match": "ends_with", "value": ".exe" } },
              "presence_check": { "check": "command_output_contains", "shell": "bash",
                                  "args": ["notes"], "contains": "1" } },
            { "kind": "application", "shape": "released_binary", "repository": notes,
              "asset": { "match": "exact", "value": "notes.zip" }, "entry": "notes",
              "version_word": 2 },
            { "kind": "package", "manager": "winget", "id": "Microsoft.PowerShell" },
            { "kind": "package", "manager": "cargo", "crate_name": "cargo-mutants",
              "source": { "source": "registry" } },
            { "kind": "package", "manager": "cargo", "crate_name": "notes",
              "source": { "source": "path", "path": "notes" } },
            { "kind": "package", "manager": "uv_tool", "name": "ruff" },
            { "kind": "package", "manager": "dart", "name": "notes",
              "source": { "source": "git", "url": "https://github.com/Alice/notes",
                          "path": "cli", "ref": "main" } },
            { "kind": "package", "manager": "dotnet_tool", "id": "dotnet-ef" },
            { "kind": "package", "manager": "fvm" },
            { "kind": "environment_variable", "shape": "variable", "name": "EDITOR",
              "value": "nvim" },
            { "kind": "environment_variable", "shape": "search_path_entry",
              "directory": { "in": "repository", "repository": notes, "path": "bin" } },
            { "kind": "environment_variable", "shape": "search_path_entry",
              "directory": { "in": "home", "path": "bin" } },
            { "kind": "symlink", "source_path": "gitconfig/.gitconfig",
              "link_path": ".gitconfig" },
            { "kind": "symlink", "source": { "repository": notes, "path": "notes.toml" },
              "link_path": "notes.toml" },
            { "kind": "registration", "registry": "claude_mcp_server", "name": "serena",
              "scope": "user", "command": "uvx" },
            { "kind": "command", "shell": "bash", "args": ["wsl --install"],
              "presence_check": on_the_path },
        ],
    })
}

fn objects_within(value: &serde_json::Value, pointer: String, found: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(fields) => {
            for (key, field) in fields {
                objects_within(field, format!("{pointer}/{key}"), found);
            }
            found.push(pointer);
        }
        serde_json::Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                objects_within(item, format!("{pointer}/{index}"), found);
            }
        }
        _ => {}
    }
}

#[test]
fn a_misspelt_key_anywhere_in_a_configuration_is_refused_naming_it() {
    for generation in [OLDEST_READABLE_GENERATION, BUILD_GENERATION] {
        let whole = a_configuration_of_every_shape(generation);
        let source = ConfigurationName::from("personal.dotconfig.json");
        parse_configuration(&whole.to_string(), &source)
            .unwrap_or_else(|refusal| panic!("generation {generation}: {refusal:#}"));
        let mut objects = Vec::new();
        objects_within(&whole, String::new(), &mut objects);

        let read_all_the_same: Vec<String> = objects
            .into_iter()
            .filter(|pointer| {
                let mut misspelt = whole.clone();
                misspelt
                    .pointer_mut(pointer)
                    .expect("an object found in the same document")["verison"] =
                    serde_json::json!("1.0.0");
                match parse_configuration(&misspelt.to_string(), &source) {
                    Ok(_) => true,
                    Err(refusal) => !format!("{refusal:#}").contains("verison"),
                }
            })
            .collect();

        assert_eq!(
            read_all_the_same,
            Vec::<String>::new(),
            "generation {generation}"
        );
    }
}

#[test]
fn a_fault_inside_a_resource_is_reported_by_its_position_in_the_list() {
    let with_an_unknown_shell = configuration_json(
        &BUILD_GENERATION.to_string(),
        r#""resources": [
                { "kind": "command", "shell": "bash", "args": ["first"] },
                { "kind": "command", "shell": "nonesuch", "args": ["second"] }
            ]"#,
    );

    let error = parse_configuration(
        &with_an_unknown_shell,
        &ConfigurationName::from("personal.dotconfig.json"),
    )
    .unwrap_err();

    let message = format!("{error:#}");
    assert!(
        message.contains("resources[1]"),
        "expected the message to name the offending resource, got: {message}"
    );
}

#[test]
fn resources_and_notices_both_default_to_empty_when_absent() {
    let configuration = parse(r#""workspaces": []"#).unwrap();

    assert!(configuration.resources.is_empty());
    assert!(configuration.notices.is_empty());
}

#[test]
fn a_notice_is_written_as_a_bare_string() {
    let configuration = parse(r#""notices": ["Sync the settings repository"]"#).unwrap();

    assert_eq!(
        configuration.notices,
        vec![DeclaredNotice::from("Sync the settings repository")]
    );
}

#[test]
fn a_configuration_cannot_pin_a_crate_to_a_git_revision_by_hand() {
    let pinned = r#""resources": [{
            "kind": "package", "manager": "cargo", "crate_name": "stop-gate",
            "source": {
                "source": "git",
                "url": "https://github.com/Alice/dotfiles",
                "revision": "426d343cd4dbf07fef70dcdfe4b65aedd9a07898"
            }
        }]"#;

    let refusal = refusal_of(pinned);

    assert!(refusal.contains("`git`"), "{refusal}");
}

#[test]
fn a_configuration_cannot_claim_a_crate_comes_from_a_workspace_by_hand() {
    let claimed = r#""resources": [{
            "kind": "package", "manager": "cargo", "crate_name": "stop-gate",
            "source": {
                "source": "workspace",
                "repository": { "owner": "Alice", "repository": "dotfiles" }
            }
        }]"#;

    let refusal = refusal_of(claimed);

    assert!(refusal.contains("`workspace`"), "{refusal}");
}

#[test]
fn a_configuration_cannot_claim_the_directory_this_program_installs_binaries_into() {
    let claimed = r#""resources": [{
            "kind": "environment_variable", "shape": "search_path_entry",
            "directory": { "in": "tool_binaries" }
        }]"#;

    let refusal = refusal_of(claimed);

    assert!(refusal.contains("`tool_binaries`"), "{refusal}");
}

#[test]
fn a_search_path_entry_in_a_repository_is_read_as_a_path_under_that_repositorys_clone() {
    let configuration = parse(
        r#""resources": [
                {
                    "kind": "environment_variable", "shape": "search_path_entry",
                    "directory": {
                        "in": "repository",
                        "repository": { "owner": "flutter", "repository": "flutter" },
                        "path": "bin"
                    }
                },
                { "kind": "repository", "owner": "flutter", "repository": "flutter" }
            ]"#,
    )
    .unwrap();

    let Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(entry)) =
        &configuration.resources[0]
    else {
        panic!("the configuration declared no search path entry");
    };
    assert_eq!(
        entry.directory,
        SearchPathDirectory::Repository {
            repository: GitHubRepository {
                owner: github_owner::Owner::try_from("flutter").expect("an owner"),
                repository: RepositoryName::from("flutter"),
            },
            path: std::path::PathBuf::from("bin"),
        }
    );
}

#[test]
fn a_variable_is_read_as_the_whole_value_it_declares() {
    let configuration = parse(
        r#""resources": [
                { "kind": "environment_variable", "shape": "variable",
                  "name": "EDITOR", "value": "nvim" }
            ]"#,
    )
    .unwrap();

    let Resource::EnvironmentVariable(EnvironmentVariable::Variable(variable)) =
        &configuration.resources[0]
    else {
        panic!("the configuration declared no variable");
    };
    assert_eq!(variable.name, VariableName::try_from("EDITOR").unwrap());
    assert_eq!(variable.value, VariableValue::from("nvim"));
}

#[test]
fn a_variable_claiming_the_search_path_is_refused_naming_the_shape_that_owns_it() {
    let claimed = r#""resources": [
            { "kind": "environment_variable", "shape": "variable",
              "name": "PATH", "value": "C:\\only\\this" }
        ]"#;

    let refusal = refusal_of(claimed);

    assert!(refusal.contains("PATH is the search path"), "{refusal}");
    assert!(refusal.contains("search path entry"), "{refusal}");
}

#[test]
fn a_released_binary_naming_no_version_arguments_is_asked_the_usual_way() {
    let configuration = parse(
        r#""resources": [{
                "kind": "application", "shape": "released_binary",
                "repository": { "owner": "BurntSushi", "repository": "ripgrep" },
                "asset": { "match": "ends_with", "value": ".zip" },
                "entry": "rg.exe",
                "version_word": 2
            }]"#,
    )
    .unwrap();

    let Resource::Application(Application::ReleasedBinary(binary)) = &configuration.resources[0]
    else {
        panic!("the configuration declared no released binary");
    };
    assert_eq!(binary.version_arguments, vec!["--version".to_owned()]);
}

#[test]
fn a_uv_tool_naming_no_interpreter_leaves_the_choice_of_one_to_uv() {
    let configuration = parse(
        r#""resources": [
                { "kind": "package", "manager": "uv_tool", "name": "serena-agent" }
            ]"#,
    )
    .unwrap();

    assert_eq!(
        configuration.resources[0],
        Resource::Package(Package::UvTool(UvToolPackage {
            name: UvToolName::from("serena-agent"),
            python: None,
            version: PackageCurrency::Latest,
        }))
    );
}

#[test]
fn kinds_converge_in_the_order_that_keeps_applications_ahead_of_symlinks() {
    let mut kinds = vec![
        ResourceKind::Command,
        ResourceKind::Symlink,
        ResourceKind::Application,
        ResourceKind::Repository,
        ResourceKind::Registration,
        ResourceKind::EnvironmentVariable,
        ResourceKind::Package,
    ];

    kinds.sort();

    assert_eq!(
        kinds,
        vec![
            ResourceKind::Repository,
            ResourceKind::Application,
            ResourceKind::Package,
            ResourceKind::EnvironmentVariable,
            ResourceKind::Symlink,
            ResourceKind::Registration,
            ResourceKind::Command,
        ]
    );
}

const NOTES: &str = r#"{ "kind": "repository", "owner": "Alice", "repository": "notes" }"#;

const LINK_INTO_NOTES: &str = r#"{
        "kind": "symlink",
        "source": {
            "repository": { "owner": "Alice", "repository": "notes" },
            "path": "plugins/common"
        },
        "link_path": ".claude/skills/common"
    }"#;

#[test]
fn a_symlink_sourced_in_a_repository_its_configuration_declares_is_read() {
    let configuration = parse(&format!(r#""resources": [{NOTES}, {LINK_INTO_NOTES}]"#)).unwrap();

    assert_eq!(configuration.names_only_declared_repositories(), Ok(()));
}

#[test]
fn a_symlink_sourced_in_a_repository_its_configuration_does_not_declare_is_refused() {
    let refusal = parse(&format!(r#""resources": [{LINK_INTO_NOTES}]"#)).unwrap_err();

    let expected = UndeclaredRepository {
        kind: ResourceKind::Symlink,
        name: ".claude/skills/common".to_owned(),
        repository: alices_notes(),
    };
    assert_eq!(
        refusal.to_string(),
        format!("the test configuration: {expected}")
    );
}

fn alices_notes() -> GitHubRepository {
    GitHubRepository {
        owner: github_owner::Owner::try_from("Alice").expect("an owner"),
        repository: RepositoryName::from("notes"),
    }
}

const NOTES_BIN_ON_THE_SEARCH_PATH: &str = r#"{
        "kind": "environment_variable", "shape": "search_path_entry",
        "directory": {
            "in": "repository",
            "repository": { "owner": "Alice", "repository": "notes" },
            "path": "bin"
        }
    }"#;

#[test]
fn a_search_path_entry_in_a_repository_the_configuration_does_not_declare_is_refused() {
    let refusal = parse(&format!(r#""resources": [{NOTES_BIN_ON_THE_SEARCH_PATH}]"#)).unwrap_err();

    let expected = UndeclaredRepository {
        kind: ResourceKind::EnvironmentVariable,
        name: "bin in Alice/notes".to_owned(),
        repository: alices_notes(),
    };
    assert_eq!(
        refusal.to_string(),
        format!("the test configuration: {expected}")
    );
}
