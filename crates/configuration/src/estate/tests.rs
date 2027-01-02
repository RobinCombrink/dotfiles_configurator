use {
    super::*,
    crate::{
        BUILD_GENERATION, CargoWorkspace, GitHubRepository, RepositoryClone, RepositoryName,
        Resource, Selector, WorkspaceRepository,
    },
    std::collections::BTreeSet,
};

fn configuration() -> Configuration {
    Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::default(),
        estate: None,
        slots_per_bank: None,
        workspaces: Vec::new(),
        resources: Vec::new(),
        notices: Vec::new(),
    }
}

fn building(workspace_owner: &str) -> Configuration {
    let mut configuration = configuration();
    configuration
        .workspaces
        .push(CargoWorkspace::from(repository(workspace_owner, "tools")));
    configuration
}

fn building_its_own_source() -> Configuration {
    let mut configuration = configuration();
    configuration.workspaces.push(CargoWorkspace {
        repository: WorkspaceRepository::ConfigurationSource,
        profile: None,
    });
    configuration
}

fn owner(spelled: &str) -> Owner {
    Owner::try_from(spelled).expect("an owner")
}

fn estate(named: &str) -> EstateName {
    EstateName::try_from(named).expect("an estate name")
}

fn estate_file(named: &str) -> EstateFileName {
    EstateFileName::from(format!("estates/{named}/estate.json"))
}

fn read(named: &str, contents: &str) -> Result<ReadEstate, EstateFileRefused> {
    ReadEstate::decoded(estate(named), estate_file(named), contents)
}

fn keying(named: &str, keys: &[&str]) -> Option<ReadEstate> {
    let keyed: Vec<String> = keys.iter().map(|key| format!(r#""{key}": {{}}"#)).collect();
    let contents = format!(
        r#"{{ "owners": {{ {} }}, "account": "Alice" }}"#,
        keyed.join(", ")
    );
    Some(read(named, &contents).expect("a readable estate file"))
}

fn repository(owned_by: &str, name: &str) -> GitHubRepository {
    GitHubRepository {
        owner: owner(owned_by),
        repository: RepositoryName::from(name),
    }
}

fn configuration_name(position: usize) -> ConfigurationName {
    ConfigurationName::from(format!("{position}.dotconfig.json"))
}

fn resolved(declared: &[(Configuration, Option<ReadEstate>)]) -> Result<Estates, EstateConflict> {
    resolved_read_from(None, declared)
}

fn resolved_read_from(
    read_from: Option<&GitHubRepository>,
    declared: &[(Configuration, Option<ReadEstate>)],
) -> Result<Estates, EstateConflict> {
    let names: Vec<ConfigurationName> = (0..declared.len()).map(configuration_name).collect();
    resolve_estates(
        &RepositoriesRoot::try_from(PathBuf::from("/repositories")).expect("a rooted directory"),
        names
            .iter()
            .zip(declared)
            .map(|(name, (configuration, estate))| ReadConfiguration {
                name,
                configuration,
                read_from,
                estate: estate.as_ref(),
            }),
    )
}

fn owners(names: &[&str]) -> BTreeSet<Owner> {
    names.iter().map(|name| owner(name)).collect()
}

#[test]
fn an_estates_owners_are_the_keys_its_estate_file_holds() {
    let estates = resolved(&[(
        building("AliceTools"),
        keying("personal", &["Alice", "AliceTools", "Bob"]),
    )])
    .unwrap();

    assert_eq!(
        estates.owners_of(&estate("personal")),
        Some(&owners(&["Alice", "AliceTools", "Bob"]))
    );
}

#[test]
fn an_estate_acts_as_the_account_its_file_names_which_need_not_be_an_owner() {
    let acting_as_a_contractor = read(
        "work",
        r#"{ "owners": { "Employer": {} }, "account": "Alice" }"#,
    )
    .unwrap();

    let estates = resolved(&[(configuration(), Some(acting_as_a_contractor))]).unwrap();

    assert_eq!(
        estates
            .accounts()
            .map(|(estate, account)| (estate.as_str(), account.as_declared()))
            .collect::<Vec<_>>(),
        vec![("work", "Alice")]
    );
}

#[test]
fn a_workspace_owner_keyed_in_another_capitalisation_is_one_of_its_estates_owners() {
    let estates =
        resolved(&[(building("alicetools"), keying("personal", &["AliceTools"]))]).unwrap();

    assert_eq!(
        estates.estate_of(&owner("alicetools")),
        Some(&estate("personal"))
    );
}

#[test]
fn a_workspace_owner_its_estate_file_does_not_key_is_refused_naming_both() {
    let refusal =
        resolved(&[(building("AliceTools"), keying("personal", &["Alice"]))]).unwrap_err();

    assert_eq!(
        refusal,
        EstateConflict::OwnerNotKeyed {
            configuration: configuration_name(0),
            owner: owner("AliceTools"),
            file: estate_file("personal"),
        }
    );
}

#[test]
fn a_workspace_of_the_configuration_source_is_its_owners_and_a_checkouts_is_no_ones() {
    let declared = [(building_its_own_source(), keying("personal", &["Alice"]))];

    let of_another_owner =
        resolved_read_from(Some(&repository("Mallory", "dotfiles")), &declared).unwrap_err();
    let of_a_checkout = resolved_read_from(None, &declared).unwrap();

    assert_eq!(
        of_another_owner,
        EstateConflict::OwnerNotKeyed {
            configuration: configuration_name(0),
            owner: owner("Mallory"),
            file: estate_file("personal"),
        }
    );
    assert_eq!(
        of_a_checkout.owners_of(&estate("personal")),
        Some(&owners(&["Alice"]))
    );
}

#[test]
fn an_estate_file_keying_one_owner_twice_is_refused_however_it_is_capitalised() {
    let refusal =
        resolved(&[(configuration(), keying("personal", &["Alice", "alice"]))]).unwrap_err();

    assert_eq!(
        refusal,
        EstateConflict::Refused(EstatesRefused::OwnerListedTwice {
            owner: owner("Alice"),
            estate: estate("personal"),
        })
    );
}

#[test]
fn the_owner_of_a_repository_a_configuration_only_clones_is_in_no_estate() {
    let mut cloning = configuration();
    cloning
        .resources
        .push(Resource::Repository(RepositoryClone {
            repository: repository("flutter", "flutter"),
            depth: None,
        }));

    let estates = resolved(&[(cloning, keying("personal", &["Alice"]))]).unwrap();

    assert_eq!(estates.estate_of(&owner("flutter")), None);
}

#[test]
fn configurations_declaring_no_estate_place_no_owner_in_any() {
    assert!(resolved(&[(configuration(), None)]).unwrap().is_empty());
}

#[test]
fn a_configuration_declaring_no_estate_is_not_checked_for_its_owners() {
    assert!(
        resolved(&[(building("AliceTools"), None)])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn two_configurations_declaring_one_estate_are_refused() {
    let refusal = resolved(&[
        (configuration(), keying("personal", &["Alice"])),
        (configuration(), keying("personal", &["Alice"])),
    ])
    .unwrap_err();

    assert_eq!(
        refusal,
        EstateConflict::DeclaredTwice {
            estate: estate("personal"),
            first: configuration_name(0),
            second: configuration_name(1),
        }
    );
}

#[test]
fn one_owner_in_two_estates_is_refused_however_it_is_capitalised() {
    let refusal = resolved(&[
        (configuration(), keying("personal", &["Alice"])),
        (configuration(), keying("work", &["Employer", "alice"])),
    ])
    .unwrap_err();

    let EstateConflict::Refused(EstatesRefused::OwnerInTwoEstates { owner: twice, .. }) = refusal
    else {
        panic!("expected the owner to be refused as in two estates, got: {refusal}");
    };
    assert_eq!(twice, owner("Alice"));
}

#[test]
fn an_estates_folder_is_linked_at_its_directory_beside_the_machines_manifest() {
    let declaration = EstateDeclaration {
        name: estate("personal"),
        folder: within("estates/personal"),
    };

    assert_eq!(
        declaration.link(),
        Symlink {
            source: LinkSource::DotfilesRepository(PathBuf::from("estates/personal")),
            link_path: Path::new(".dotconfig").join("estates").join("personal"),
        }
    );
}

fn within(folder: &str) -> WithinTheRepository {
    WithinTheRepository::try_from(PathBuf::from(folder)).expect("a folder within the repository")
}

fn declared(folder: &str) -> Result<EstateDeclaration, serde_json::Error> {
    serde_json::from_value(serde_json::json!({ "name": "personal", "folder": folder }))
}

#[test]
fn an_estate_folder_within_the_repository_is_read_as_declared() {
    assert_eq!(
        declared("estates/personal").unwrap().folder,
        within("estates/personal")
    );
}

#[test]
fn an_estate_folder_climbing_out_of_the_repository_is_refused_when_the_configuration_is_read() {
    assert_eq!(
        declared("estates/../../personal").unwrap_err().to_string(),
        OutsideTheRepository::Climbing(PathBuf::from("estates/../../personal")).to_string()
    );
}

#[test]
fn an_estate_folder_rooted_outside_the_repository_is_refused_when_the_configuration_is_read() {
    assert_eq!(
        declared("/estates/personal").unwrap_err().to_string(),
        OutsideTheRepository::Rooted(PathBuf::from("/estates/personal")).to_string()
    );
}

#[test]
fn an_estate_file_within_the_repository_is_named_with_forward_slashes_whatever_the_platform() {
    let declaration = EstateDeclaration {
        name: estate("personal"),
        folder: WithinTheRepository::try_from(Path::new("estates").join("personal")).unwrap(),
    };

    assert_eq!(
        declaration.file_within_the_repository().to_string(),
        "estates/personal/estate.json"
    );
}

#[test]
fn an_estate_files_owners_are_the_keys_of_its_owners_object_whatever_their_values_hold() {
    let estate = read(
        "personal",
        r#"{
            "$schema": "./estate.schema.json",
            "owners": {
                "Alice": { "tracker": { "github": {} }, "labels": { "ready": "kind/apply" } },
                "AliceTools": 7
            },
            "account": "Alice",
            "anything": ["else"]
        }"#,
    )
    .unwrap();

    assert_eq!(
        estate.declares.owners(),
        [owner("Alice"), owner("AliceTools")]
    );
}

#[test]
fn an_estate_file_holding_no_owners_object_is_refused_naming_the_file() {
    let refused = read("personal", r#"{ "account": "Alice" }"#).unwrap_err();

    assert_eq!(refused.file, estate_file("personal"));
    assert!(refused.to_string().contains("owners"), "{refused}");
}

#[test]
fn an_estate_file_keying_something_github_would_not_name_as_an_owner_is_refused() {
    let refused = read(
        "personal",
        r#"{ "owners": { "Alice": {}, "Not An Owner": {} }, "account": "Alice" }"#,
    )
    .unwrap_err();

    assert!(refused.to_string().contains("Not An Owner"), "{refused}");
}

#[test]
fn an_estate_file_that_does_not_say_how_its_estate_reaches_github_is_refused_naming_the_file() {
    for (contents, field) in [
        (r#"{ "owners": { "Alice": {} } }"#, "."),
        (r#"{ "owners": ["Alice"], "account": "Alice" }"#, "owners"),
        (
            r#"{ "owners": { "Alice": {} }, "account": "Not An Owner" }"#,
            "account",
        ),
        ("owners: Alice", "."),
    ] {
        let refused = read("personal", contents).unwrap_err();

        assert_eq!(
            (refused.file, refused.fault.0.field.as_str()),
            (estate_file("personal"), field),
            "{contents}"
        );
    }
}
