use {
    super::*,
    crate::configuration::{
        BUILD_GENERATION, EstateDeclaration, MachineClass, RepositoryName, RepositoryOwner,
        Unreadable,
    },
};

const REPOSITORIES_ROOT: &str = "/repositories";

fn estate(name: &str) -> EstateName {
    EstateName::try_from(name).expect("an estate name")
}

fn owner(login: &str) -> Owner {
    Owner::try_from(login).expect("an owner")
}

fn roots() -> Arc<EstateRoots> {
    EstateRoots::under(
        &RepositoriesRoot::try_from(PathBuf::from(REPOSITORIES_ROOT)).expect("a rooted directory"),
        Estates::default()
            .with(
                estate("personal"),
                [owner("Alice")],
                machine_manifest_document::v1::Account::try_from("Alice").unwrap(),
            )
            .and_then(|estates| {
                estates.with(
                    estate("work"),
                    [owner("Employer")],
                    machine_manifest_document::v1::Account::try_from("Employer").unwrap(),
                )
            })
            .expect("two estates of distinct owners"),
    )
}
const HOME_DIRECTORY: &str = HOME_DIRECTORY_IN_TESTS;

fn dotfiles() -> GitHubRepository {
    GitHubRepository {
        owner: RepositoryOwner::from("Alice"),
        repository: RepositoryName::from("dotfiles"),
    }
}

fn document(applies_to: &str, body: &str) -> Configuration {
    document_acting_as("Alice", applies_to, body)
}

fn document_acting_as(account: &str, applies_to: &str, body: &str) -> Configuration {
    let applies_to = selector_written(applies_to);
    let written = format!(
        r#"{{ "version": "{BUILD_GENERATION}", "applies_to": {applies_to},
               "github_account": "{account}", {body} }}"#
    );
    crate::configuration::parse_configuration(
        &written,
        &ConfigurationName::from("the test configuration"),
    )
    .unwrap_or_else(|refusal: Unreadable| panic!("{refusal}"))
    .configuration
}

fn read_from_the_repository_of(
    account: &str,
    applies_to: &str,
    body: &str,
) -> ResolvedConfiguration {
    ResolvedConfiguration::read(
        ConfigurationName::from(applies_to),
        document_acting_as(account, applies_to, body),
        SourceLocation::Repository(GitHubRepository {
            owner: RepositoryOwner::from(account),
            repository: RepositoryName::from("dotfiles"),
        }),
        &roots(),
    )
    .unwrap_or_else(|refusal| panic!("{refusal}"))
}

fn read_from_the_dotfiles_repository(applies_to: &str, body: &str) -> ResolvedConfiguration {
    read_from_the_repository_of("Alice", applies_to, body)
}

fn read_from_a_checkout(applies_to: &str, body: &str) -> ResolvedConfiguration {
    ResolvedConfiguration::read(
        ConfigurationName::from(applies_to),
        document(applies_to, body),
        SourceLocation::Checkout(
            AbsoluteDirectory::of(std::env::temp_dir().join("checkout"))
                .expect("a temporary directory is absolute"),
        ),
        &roots(),
    )
    .unwrap_or_else(|refusal| panic!("{refusal}"))
}

fn merged(configurations: Vec<ResolvedConfiguration>) -> Result<DesiredState, Irreconcilable> {
    DesiredState::of(
        configurations,
        RenderedManifest::try_from(crate::configuration::MachineManifest {
            repositories_directory_path: crate::configuration::RepositoriesDirectory::try_from(
                Path::new(REPOSITORIES_ROOT).join("Personal"),
            )
            .expect("a rooted directory"),
            estates: crate::configuration::Estates::default(),
            slots_per_bank: None,
            recorded_run: crate::configuration::RecordedRun {
                class: MachineClass::Personal,
                configuration_sources: Vec::new(),
            },
        })
        .expect("a manifest naming a directory spelled in UTF-8 renders"),
        Path::new(HOME_DIRECTORY),
    )
}

const SYMLINK: &str = r#""resources": [{
        "kind": "symlink", "source_path": "gitconfig/.gitconfig", "link_path": ".gitconfig"
    }]"#;

const EMPTY: &str = r#""resources": []"#;

fn a_readable_set(personal: &str) -> Result<DesiredState, Irreconcilable> {
    merged(vec![
        read_from_the_dotfiles_repository("everywhere", EMPTY),
        read_from_the_dotfiles_repository("personal", personal),
    ])
}

#[test]
fn a_configuration_read_from_a_repository_contributes_that_repository_as_a_clone() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    assert_eq!(
        desired_state
            .other_than_what_every_change_set_carries()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["repository Alice/dotfiles".to_owned()]
    );
}

#[test]
fn every_change_set_carries_the_machine_manifest() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    assert!(
        desired_state
            .undeclared
            .contains(&Identity::MachineManifest),
        "{:?}",
        desired_state.undeclared
    );
}

#[test]
fn the_machine_manifest_names_the_repositories_directory_it_was_given() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    let manifests: Vec<String> = desired_state
        .resources
        .iter()
        .filter(|resource| {
            resource.identity(Path::new(HOME_DIRECTORY)) == Some(Identity::MachineManifest)
        })
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        manifests,
        vec![format!(
            "registration machine manifest naming {}",
            Path::new(REPOSITORIES_ROOT).join("Personal").display()
        )]
    );
}

#[test]
fn every_change_set_carries_the_currency_of_the_build_producing_it() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    let claimed: Vec<Identity> = desired_state
        .resources
        .iter()
        .filter_map(|resource| resource.identity(Path::new(HOME_DIRECTORY)))
        .collect();
    assert!(
        claimed.contains(&Identity::InstalledBinary(
            currency::own_currency().installed_name()
        )),
        "{claimed:?}"
    );
}

#[test]
fn the_update_of_the_running_build_is_enacted_before_every_other_resource() {
    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", SYMLINK),
        read_from_the_dotfiles_repository("personal", EMPTY),
    ])
    .unwrap();

    let mut ordered = desired_state.resources.clone();
    ordered.reverse();
    ordered.sort_by_key(ResolvedResource::precedence);

    assert!(
        ordered[0].replaces_the_running_build(),
        "{:?}",
        ordered.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
}

#[test]
fn every_change_set_carries_the_directory_this_program_installs_binaries_into() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    let claimed: Vec<Identity> = desired_state
        .resources
        .iter()
        .filter_map(|resource| resource.identity(Path::new(HOME_DIRECTORY)))
        .collect();
    assert!(
        claimed.contains(&Identity::SearchPathEntry(
            SearchPathDirectory::ToolBinaries
        )),
        "{claimed:?}"
    );
}

#[test]
fn every_change_set_carries_the_directory_this_program_installs_its_prerequisites_into() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    let claimed: Vec<Identity> = desired_state
        .resources
        .iter()
        .filter_map(|resource| resource.identity(Path::new(HOME_DIRECTORY)))
        .collect();
    assert!(
        claimed.contains(&Identity::SearchPathEntry(
            SearchPathDirectory::Prerequisites
        )),
        "{claimed:?}"
    );
}

#[test]
fn a_configuration_read_out_of_a_checkout_waits_for_no_clone() {
    let desired_state = merged(vec![
        read_from_a_checkout("everywhere", EMPTY),
        read_from_a_checkout("personal", SYMLINK),
    ])
    .unwrap();

    let symlink = desired_state
        .resources
        .iter()
        .find(|resource| resource.kind() == ResourceKind::Symlink)
        .expect("the personal configuration declared a symlink");
    assert!(
        symlink.requirements().is_empty(),
        "{:?}",
        symlink.requirements()
    );
}

#[test]
fn a_symlink_out_of_a_clone_waits_for_the_repository_that_holds_it() {
    let desired_state = a_readable_set(SYMLINK).unwrap();

    let symlink = desired_state
        .resources
        .iter()
        .find(|resource| resource.kind() == ResourceKind::Symlink)
        .expect("the personal configuration declared a symlink");
    assert_eq!(
        symlink.requirements(),
        vec![Requirement::ClonedRepository {
            repository: dotfiles(),
            clone_directory: Path::new(REPOSITORIES_ROOT)
                .join("personal")
                .join("dotfiles"),
        }]
    );
}

const SYMLINK_INTO_NOTES: &str = r#""resources": [
        { "kind": "repository", "owner": "Alice", "repository": "notes" },
        {
            "kind": "symlink",
            "source": {
                "repository": { "owner": "Alice", "repository": "notes" },
                "path": "plugins/common"
            },
            "link_path": ".claude/skills/common"
        }
    ]"#;

#[test]
fn a_symlink_sourced_in_a_declared_repository_waits_for_that_repositorys_clone() {
    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", EMPTY),
        read_from_a_checkout("personal", SYMLINK_INTO_NOTES),
    ])
    .unwrap();

    let symlink = desired_state
        .resources
        .iter()
        .find(|resource| resource.kind() == ResourceKind::Symlink)
        .expect("the personal configuration declared a symlink");
    assert_eq!(
        symlink.requirements(),
        vec![Requirement::ClonedRepository {
            repository: GitHubRepository {
                owner: RepositoryOwner::from("Alice"),
                repository: RepositoryName::from("notes"),
            },
            clone_directory: Path::new(REPOSITORIES_ROOT).join("personal").join("notes"),
        }]
    );
}

fn cloned_repositories(desired_state: &DesiredState) -> Vec<Identity> {
    desired_state
        .resources
        .iter()
        .filter_map(|resource| resource.identity(Path::new(HOME_DIRECTORY)))
        .filter(|identity| matches!(identity, Identity::ClonedRepository(_)))
        .collect()
}

fn checkout() -> SourceLocation {
    SourceLocation::Checkout(
        AbsoluteDirectory::of(std::env::temp_dir().join("checkout"))
            .expect("a temporary directory is absolute"),
    )
}

const DECLARING_STRANGERS_TOOLS: &str = r#""resources": [{
        "kind": "repository", "owner": "Stranger", "repository": "tools"
    }]"#;

#[test]
fn a_repository_clones_into_the_root_of_the_estate_holding_its_owner() {
    let desired_state = merged(vec![
        read_from_the_repository_of("Alice", "everywhere", EMPTY),
        read_from_the_repository_of("Employer", "everywhere", EMPTY),
    ])
    .unwrap();

    assert_eq!(
        cloned_repositories(&desired_state),
        vec![
            Identity::ClonedRepository(
                Path::new(REPOSITORIES_ROOT)
                    .join("personal")
                    .join("dotfiles")
            ),
            Identity::ClonedRepository(Path::new(REPOSITORIES_ROOT).join("work").join("dotfiles")),
        ]
    );
}

#[test]
fn a_repository_whose_owner_is_in_no_estate_clones_into_the_estate_its_configuration_declares() {
    let mut declaring = document("work", DECLARING_STRANGERS_TOOLS);
    declaring.estate = Some(EstateDeclaration {
        name: estate("work"),
        folder: crate::configuration::WithinTheRepository::try_from(PathBuf::from("estates/work"))
            .expect("a folder within the repository"),
    });
    let work = ResolvedConfiguration::read(
        ConfigurationName::from("work"),
        declaring,
        checkout(),
        &roots(),
    )
    .unwrap();

    let desired_state = merged(vec![work]).unwrap();

    assert_eq!(
        cloned_repositories(&desired_state),
        vec![Identity::ClonedRepository(
            Path::new(REPOSITORIES_ROOT).join("work").join("tools")
        )]
    );
}

#[test]
fn a_configuration_declaring_no_estate_is_refused_for_a_repository_whose_owner_is_in_none() {
    let refusal = ResolvedConfiguration::read(
        ConfigurationName::from("personal"),
        document("personal", DECLARING_STRANGERS_TOOLS),
        checkout(),
        &roots(),
    )
    .err()
    .expect("the repository has no estate root");

    assert_eq!(
        refusal.to_string(),
        "personal declares repository Stranger/tools, whose owner Stranger is in no estate, and \
         declares no estate of its own to clone Stranger/tools into. Key Stranger in an \
         estate's owners, or declare an estate in personal."
    );
}

#[test]
fn a_configuration_read_from_a_repository_whose_owner_is_in_no_estate_is_refused() {
    let refusal = ResolvedConfiguration::read(
        ConfigurationName::from("everywhere"),
        document_acting_as("Stranger", "everywhere", EMPTY),
        SourceLocation::Repository(GitHubRepository {
            owner: RepositoryOwner::from("Stranger"),
            repository: RepositoryName::from("dotfiles"),
        }),
        &roots(),
    )
    .err()
    .expect("the source has no estate root");

    assert!(
        matches!(&refusal, Unplaced::Source { repository, .. } if repository.owner.as_ref() == "Stranger"),
        "{refusal}"
    );
}

#[test]
fn two_identical_claims_on_one_fact_collapse_to_a_single_resource() {
    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", SYMLINK),
        read_from_the_dotfiles_repository("personal", SYMLINK),
    ])
    .unwrap();

    assert_eq!(
        desired_state
            .resources
            .iter()
            .filter(|resource| resource.kind() == ResourceKind::Symlink)
            .count(),
        1
    );
}

#[test]
fn configurations_of_one_source_declaring_and_not_declaring_an_estate_claim_alike() {
    let personal = || {
        let mut declaring = document("personal", SYMLINK);
        declaring.estate = Some(EstateDeclaration {
            name: estate("personal"),
            folder: crate::configuration::WithinTheRepository::try_from(PathBuf::from(
                "estates/personal",
            ))
            .expect("a folder within the repository"),
        });
        ResolvedConfiguration::read(
            ConfigurationName::from("personal"),
            declaring,
            SourceLocation::Repository(dotfiles()),
            &roots(),
        )
        .unwrap()
    };
    let symlinks = |desired_state: &DesiredState| {
        desired_state
            .resources
            .iter()
            .filter(|resource| resource.kind() == ResourceKind::Symlink)
            .count()
    };
    let alone = merged(vec![personal()]).unwrap();

    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", SYMLINK),
        personal(),
    ])
    .unwrap_or_else(|refusal| panic!("{refusal}"));

    assert_eq!(
        cloned_repositories(&desired_state),
        vec![Identity::ClonedRepository(
            Path::new(REPOSITORIES_ROOT)
                .join("personal")
                .join("dotfiles")
        )]
    );
    assert_eq!(symlinks(&desired_state), symlinks(&alone));
}

#[test]
fn two_conflicting_claims_on_one_fact_are_rejected_naming_both_sources() {
    let elsewhere = r#""resources": [{
            "kind": "symlink", "source_path": "other/.gitconfig", "link_path": ".gitconfig"
        }]"#;

    let error = merged(vec![
        read_from_the_dotfiles_repository("everywhere", SYMLINK),
        read_from_the_dotfiles_repository("personal", elsewhere),
    ])
    .unwrap_err();

    let message = error.to_string();
    assert!(
        message.contains("everywhere") && message.contains("personal"),
        "{message}"
    );
}

#[test]
fn a_search_path_entry_resolving_to_two_directories_is_refused() {
    let entry = r#""resources": [
            { "kind": "repository", "owner": "Stranger", "repository": "tools" },
            {
                "kind": "environment_variable", "shape": "search_path_entry",
                "directory": {
                    "in": "repository",
                    "repository": { "owner": "Stranger", "repository": "tools" },
                    "path": "bin"
                }
            }
        ]"#;
    let declaring = |estate_name: &str| {
        let mut declaring = document(estate_name, entry);
        declaring.estate = Some(EstateDeclaration {
            name: estate(estate_name),
            folder: crate::configuration::WithinTheRepository::try_from(
                PathBuf::from("estates").join(estate_name),
            )
            .expect("a folder within the repository"),
        });
        ResolvedConfiguration::read(
            ConfigurationName::from(estate_name),
            declaring,
            SourceLocation::Repository(dotfiles()),
            &roots(),
        )
        .unwrap_or_else(|refusal| panic!("{refusal}"))
    };

    let refused = merged(vec![declaring("personal"), declaring("work")]);

    let Err(Irreconcilable::ConflictingClaims { identity, .. }) = refused else {
        panic!("expected two directories to conflict, got {refused:?}");
    };
    assert!(
        matches!(identity, Identity::SearchPathEntry(_)),
        "{identity:?}"
    );
}

#[test]
fn commands_never_conflict_with_one_another_because_they_claim_nothing() {
    let command = r#""resources": [
            { "kind": "command", "shell": "command_prompt", "args": ["wsl"] }
        ]"#;

    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", command),
        read_from_the_dotfiles_repository("personal", command),
    ])
    .unwrap();

    assert_eq!(
        desired_state
            .resources
            .iter()
            .filter(|resource| resource.kind() == ResourceKind::Command)
            .count(),
        2
    );
}

#[test]
fn a_workspace_declared_by_two_configurations_collapses_to_one() {
    let workspace = r#""workspaces": [
            { "repository": { "owner": "Alice", "repository": "dotfiles" } }
        ]"#;

    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", workspace),
        read_from_the_dotfiles_repository("personal", workspace),
    ])
    .unwrap();

    assert_eq!(desired_state.workspaces.len(), 1);
}

const WORKSPACE: &str = r#""workspaces": [
        { "repository": { "owner": "Alice", "repository": "dotfiles" } }
    ]"#;

fn declaring_the_personal_estate(body: &str) -> ResolvedConfiguration {
    let mut declaring = document("personal", body);
    declaring.estate = Some(EstateDeclaration {
        name: estate("personal"),
        folder: crate::configuration::WithinTheRepository::try_from(PathBuf::from(
            "estates/personal",
        ))
        .expect("a folder within the repository"),
    });
    ResolvedConfiguration::read(
        ConfigurationName::from("personal"),
        declaring,
        SourceLocation::Repository(dotfiles()),
        &roots(),
    )
    .unwrap()
}

#[test]
fn a_workspace_declared_with_and_without_an_estate_by_one_source_is_kept_once() {
    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", WORKSPACE),
        declaring_the_personal_estate(WORKSPACE),
    ])
    .unwrap_or_else(|refusal| panic!("{refusal}"));

    assert_eq!(desired_state.workspaces.len(), 1);
}

#[test]
fn members_of_a_workspace_declared_with_and_without_an_estate_claim_alike() {
    let only = |configuration| {
        merged(vec![configuration])
            .unwrap_or_else(|refusal| panic!("{refusal}"))
            .workspaces
            .remove(0)
    };
    let reading = crate::machine::workspace_reading::WorkspaceReading {
        revision: crate::machine::workspace_reading::Revision::from("a revision"),
        members: BTreeMap::from([(
            CrateName::from("claude-session"),
            crate::machine::workspace_reading::MemberReading {
                desired: crate::machine::workspace_reading::Fingerprint {
                    crate_subtree: crate::machine::workspace_reading::ObjectHash::from("a tree"),
                    workspace_bindings: BTreeMap::new(),
                    lock_closure: crate::machine::workspace_reading::ObjectHash::from("a lock"),
                    dependency_subtrees: BTreeMap::new(),
                },
                binaries: std::collections::BTreeSet::new(),
            },
        )]),
    };
    let members: Vec<ChangeSetResource> = [
        only(read_from_the_dotfiles_repository("everywhere", WORKSPACE)),
        only(declaring_the_personal_estate(WORKSPACE)),
    ]
    .iter()
    .flat_map(|workspace| workspace.members(&reading))
    .map(ChangeSetResource::Member)
    .collect();

    let claims = crate::convergence::resolve::reject_conflicting_claims(
        &members,
        Path::new(HOME_DIRECTORY_IN_TESTS),
    );

    assert!(claims.is_ok(), "{claims:?}");
}

#[test]
fn a_command_declares_no_identity() {
    let desired_state = a_readable_set(
        r#""resources": [{ "kind": "command", "shell": "command_prompt", "args": ["wsl"] }]"#,
    )
    .unwrap();

    let command = desired_state
        .resources
        .iter()
        .find(|resource| resource.kind() == ResourceKind::Command)
        .expect("the personal configuration declared a command");
    assert_eq!(command.identity(Path::new(HOME_DIRECTORY)), None);
}

#[test]
fn a_released_binary_claims_the_name_its_entry_carries_rather_than_the_whole_path() {
    let desired_state = a_readable_set(
        r#""resources": [{
                "kind": "application", "shape": "released_binary",
                "repository": { "owner": "BurntSushi", "repository": "ripgrep" },
                "asset": { "match": "ends_with", "value": ".zip" },
                "entry": "bin/rg",
                "version_word": 2
            }]"#,
    )
    .unwrap();

    let binary = desired_state
        .other_than_what_every_change_set_carries()
        .into_iter()
        .find(|resource| resource.kind() == ResourceKind::Application)
        .expect("the personal configuration declared a released binary");
    assert_eq!(
        binary.identity(Path::new(HOME_DIRECTORY)),
        Some(Identity::InstalledBinary(
            crate::configuration::BinaryName::try_from("rg").expect("a binary name")
        ))
    );
}

#[test]
fn a_resource_acts_as_the_account_of_the_configuration_that_declared_it() {
    let desired_state = merged(vec![
        read_from_the_repository_of("Alice", "everywhere", EMPTY),
        read_from_the_repository_of("Employer", "work", SYMLINK),
    ])
    .unwrap();

    let symlink = desired_state
        .other_than_what_every_change_set_carries()
        .into_iter()
        .find(|resource| resource.kind() == ResourceKind::Symlink)
        .expect("the work configuration declared a symlink");

    assert_eq!(symlink.account(), Some(&GitHubAccount::from("Employer")));
}

#[test]
fn a_set_holding_only_a_configuration_for_every_machine_loads() {
    let loaded = merged(vec![read_from_the_dotfiles_repository(
        "everywhere",
        SYMLINK,
    )]);

    assert!(loaded.is_ok(), "{:?}", loaded.err());
}

#[test]
fn a_set_holding_only_a_configuration_for_this_class_loads() {
    let loaded = merged(vec![read_from_the_dotfiles_repository("personal", SYMLINK)]);

    assert!(loaded.is_ok(), "{:?}", loaded.err());
}

#[test]
fn the_programs_own_resources_take_the_runs_origin_holding_no_account() {
    let desired_state = merged(vec![read_from_the_dotfiles_repository("personal", EMPTY)]).unwrap();
    let declared = desired_state.other_than_what_every_change_set_carries();

    let own: Vec<&ResolvedResource> = desired_state
        .resources
        .iter()
        .filter(|resource| !declared.contains(resource))
        .collect();

    assert_eq!(own.len(), 4, "{own:?}");
    assert!(
        own.iter().all(|resource| resource.is_the_runs()
            && resource.account().is_none()
            && resource.files_root().is_none()
            && resource.clone_directory(&dotfiles()).is_none()),
        "{own:?}"
    );
}

fn selector_written(applies_to: &str) -> String {
    match applies_to {
        "everywhere" => "{}".to_owned(),
        class => format!(r#"{{ "class": "{class}" }}"#),
    }
}
