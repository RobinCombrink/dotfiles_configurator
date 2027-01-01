use {
    super::*,
    crate::RepositoryName,
    github_owner::Owner,
    serde_json::{Value, json},
};

fn dotfiles() -> GitHubRepository {
    GitHubRepository {
        owner: Owner::try_from("Alice").expect("an owner"),
        repository: RepositoryName::from("dotfiles"),
    }
}

fn read(declared: Value) -> Result<CargoWorkspace, String> {
    serde_json::from_value(declared).map_err(|refusal| refusal.to_string())
}

#[test]
fn a_workspace_names_a_github_repository_or_the_configuration_source() {
    let on_github = json!({ "repository": { "owner": "Alice", "repository": "dotfiles" } });
    let of_the_source = json!({ "repository": "configuration_source", "profile": "cloud" });

    assert_eq!(
        read(on_github.clone()),
        Ok(CargoWorkspace::from(dotfiles()))
    );
    assert_eq!(
        read(of_the_source.clone()),
        Ok(CargoWorkspace {
            repository: WorkspaceRepository::ConfigurationSource,
            profile: Some(BuildProfile::from("cloud")),
        })
    );
    for declared in [on_github, of_the_source] {
        let written = serde_json::to_value(read(declared.clone()).unwrap()).unwrap();
        assert_eq!(written, declared);
    }
}

#[test]
fn a_workspace_repository_of_any_other_string_is_refused_naming_the_string() {
    let refusal = read(json!({ "repository": "configuration-source" })).unwrap_err();

    assert!(refusal.contains("\"configuration-source\""), "{refusal}");
}

#[test]
fn a_misspelt_key_inside_a_workspaces_repository_is_refused_naming_the_key() {
    let refusal = read(json!({
        "repository": { "owner": "Alice", "repositry": "dotfiles" }
    }))
    .unwrap_err();

    assert!(refusal.contains("`repositry`"), "{refusal}");
}
