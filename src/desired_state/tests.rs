use {
    super::*,
    crate::test_support::{HOME_DIRECTORY, other_than_what_every_change_set_carries},
    configuration::{
        BUILD_GENERATION, EstateDeclaration, Host, Labels, LinkPath, MachineClass, MachineManifest,
        RepositoryName, SlotsPerBank, Unreadable, VariableName,
    },
    estates::{Account, Reach},
    machine_manifest_document::RepositoriesRoot,
};

const REPOSITORIES_ROOT: &str = if cfg!(windows) {
    r"C:\repositories"
} else {
    "/repositories"
};

fn estate(name: &str) -> EstateName {
    EstateName::try_from(name).expect("an estate name")
}

fn owner(login: &str) -> Owner {
    Owner::try_from(login).expect("an owner")
}

fn repositories_root() -> RepositoriesRoot {
    RepositoriesRoot::try_from(PathBuf::from(REPOSITORIES_ROOT)).expect("a rooted directory")
}

fn roots() -> Arc<EstateRoots> {
    EstateRoots::of(
        Estates::beneath(repositories_root())
            .with(
                estate("personal"),
                [owner("Alice")],
                Account::try_from("Alice").unwrap(),
            )
            .and_then(|estates| {
                estates.with(
                    estate("work"),
                    [owner("Employer")],
                    Account::try_from("Employer").unwrap(),
                )
            })
            .expect("two estates of distinct owners"),
    )
    .expect("an absolute repositories root")
}

fn dotfiles() -> GitHubRepository {
    GitHubRepository {
        owner: owner("Alice"),
        repository: RepositoryName::from("dotfiles"),
    }
}

fn document(applies_to: &str, body: &str) -> Configuration {
    let applies_to = crate::seeders::selector_written(applies_to);
    let written =
        format!(r#"{{ "version": "{BUILD_GENERATION}", "applies_to": {applies_to}, {body} }}"#);
    configuration::parse_configuration(&written, &ConfigurationName::from("the test configuration"))
        .unwrap_or_else(|refusal: Unreadable| panic!("{refusal}"))
        .configuration
}

fn read_from_the_repository_of(
    owned_by: &str,
    applies_to: &str,
    body: &str,
) -> ResolvedConfiguration {
    ResolvedConfiguration::read(
        ConfigurationName::from(applies_to),
        document(applies_to, body),
        SourceLocation::Repository(GitHubRepository {
            owner: owner(owned_by),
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
        checkout(),
        &roots(),
    )
    .unwrap_or_else(|refusal| panic!("{refusal}"))
}

fn merged(configurations: Vec<ResolvedConfiguration>) -> Result<DesiredState, Irreconcilable> {
    DesiredState::of(
        configurations,
        RenderedManifest::try_from(MachineManifest {
            labels: Labels {
                class: MachineClass::Personal,
                host: Host::Workstation,
            },
            configuration_sources: Vec::new(),
            repositories_root: repositories_root(),
            estates: Vec::new(),
            slots_per_bank: SlotsPerBank::Two,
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
        other_than_what_every_change_set_carries(&desired_state)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["repository Alice/dotfiles".to_owned()]
    );
}

#[test]
fn every_change_set_carries_the_machine_manifest() {
    let desired_state = a_readable_set(EMPTY).unwrap();

    let carried: Vec<Identity> = desired_state
        .resources
        .iter()
        .filter(|resource| resource.is_the_runs())
        .filter_map(|resource| resource.identity(Path::new(HOME_DIRECTORY)))
        .collect();
    assert!(carried.contains(&Identity::MachineManifest), "{carried:?}");
}

#[test]
fn the_machine_manifest_names_the_repositories_root_it_was_given() {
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
            "registration machine manifest naming {REPOSITORIES_ROOT}"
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
                owner: owner("Alice"),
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
        folder: configuration::WithinTheRepository::try_from(PathBuf::from("estates/work"))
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
        refusal,
        Unplaced::Declared {
            configuration: ConfigurationName::from("personal"),
            declared: "repository Stranger/tools".to_owned(),
            repository: GitHubRepository {
                owner: owner("Stranger"),
                repository: RepositoryName::from("tools"),
            },
        }
    );
}

#[test]
fn a_configuration_read_from_a_repository_whose_owner_is_in_no_estate_is_refused() {
    let refusal = ResolvedConfiguration::read(
        ConfigurationName::from("everywhere"),
        document("everywhere", EMPTY),
        SourceLocation::Repository(GitHubRepository {
            owner: owner("Stranger"),
            repository: RepositoryName::from("dotfiles"),
        }),
        &roots(),
    )
    .err()
    .expect("the source has no estate root");

    assert!(
        matches!(&refusal, Unplaced::Source { repository, .. } if repository.owner == owner("Stranger")),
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
            folder: configuration::WithinTheRepository::try_from(PathBuf::from("estates/personal"))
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
            .filter_map(|resource| resource.identity(Path::new(HOME_DIRECTORY)))
            .collect::<Vec<_>>()
    };
    let link_at = |link_path: &str| {
        Identity::Symlink(LinkPath::under_home(
            Path::new(HOME_DIRECTORY),
            Path::new(link_path),
        ))
    };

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
    assert_eq!(
        symlinks(&desired_state),
        [
            link_at(".gitconfig"),
            link_at(".dotconfig/estates/personal")
        ]
    );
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

    let Irreconcilable::ConflictingClaims { first, second, .. } = error else {
        panic!("expected two claims in conflict, got {error:?}");
    };
    assert_eq!(first.by, ConfigurationName::from("everywhere"));
    assert_eq!(second.by, ConfigurationName::from("personal"));
}

#[test]
fn a_configuration_for_every_machine_applies_alongside_the_machines_own() {
    let desired_state = merged(vec![
        read_from_the_dotfiles_repository("everywhere", SYMLINK),
        read_from_the_dotfiles_repository(
            "personal",
            r#""resources": [{
                "kind": "symlink", "source_path": "npm/.npmrc", "link_path": ".npmrc"
            }]"#,
        ),
    ])
    .unwrap();

    let linked: Vec<&Path> = desired_state
        .resources
        .iter()
        .filter_map(|resource| match resource.declared() {
            Resource::Symlink(symlink) => Some(symlink.link_path.as_path()),
            _ => None,
        })
        .collect();
    assert_eq!(linked, [Path::new(".gitconfig"), Path::new(".npmrc")]);
}

#[test]
fn two_configurations_setting_one_variable_differently_are_refused_however_each_spells_its_name() {
    let setting = |name: &str, value: &str| {
        format!(
            r#""resources": [{{ "kind": "environment_variable", "shape": "variable",
                                "name": "{name}", "value": "{value}" }}]"#
        )
    };

    let refusal = merged(vec![
        read_from_the_dotfiles_repository("everywhere", &setting("EDITOR", "nvim")),
        read_from_the_dotfiles_repository("personal", &setting("Editor", "code")),
    ])
    .unwrap_err();

    let Irreconcilable::ConflictingClaims { identity, .. } = refusal else {
        panic!("expected conflicting claims, got: {refusal}");
    };
    assert_eq!(
        identity,
        Identity::EnvironmentVariable(VariableName::try_from("editor").expect("a variable name"))
    );
}

#[test]
fn two_configurations_declaring_the_flutter_sdk_differently_are_refused() {
    let newest = r#""resources": [{ "kind": "package", "manager": "fvm" }]"#;
    let pinned = r#""resources": [{
            "kind": "package", "manager": "fvm", "version": "3.44.8"
        }]"#;

    let refusal = merged(vec![
        read_from_the_dotfiles_repository("everywhere", newest),
        read_from_the_dotfiles_repository("personal", pinned),
    ])
    .unwrap_err();

    let Irreconcilable::ConflictingClaims { identity, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(identity, Identity::FlutterSdk);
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
            folder: configuration::WithinTheRepository::try_from(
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

fn declaring_an_estate(name: &str, body: &str, location: SourceLocation) -> ResolvedConfiguration {
    let mut declaring = document("personal", body);
    declaring.estate = Some(EstateDeclaration {
        name: estate(name),
        folder: configuration::WithinTheRepository::try_from(Path::new("estates").join(name))
            .expect("a folder within the repository"),
    });
    ResolvedConfiguration::read(ConfigurationName::from(name), declaring, location, &roots())
        .unwrap()
}

fn declaring_the_personal_estate(body: &str) -> ResolvedConfiguration {
    declaring_an_estate("personal", body, SourceLocation::Repository(dotfiles()))
}

fn declaring_the_personal_estate_from_a_checkout(body: &str) -> ResolvedConfiguration {
    declaring_an_estate("personal", body, checkout())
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

fn only(configuration: ResolvedConfiguration) -> ResolvedWorkspace {
    let mut workspaces = merged(vec![configuration])
        .unwrap_or_else(|refusal| panic!("{refusal}"))
        .workspaces;
    assert_eq!(workspaces.len(), 1, "{workspaces:?}");
    workspaces.remove(0)
}

fn workspace_built_with(profile: &str) -> String {
    format!(
        r#""workspaces": [{{
            "repository": {{ "owner": "Alice", "repository": "dotfiles" }},
            "profile": "{profile}"
        }}]"#
    )
}

#[test]
fn a_workspace_naming_the_release_profile_and_one_naming_none_are_one_workspace() {
    let kept_beside_one_naming_none = |profile: &str| {
        merged(vec![
            read_from_the_dotfiles_repository("everywhere", WORKSPACE),
            read_from_the_dotfiles_repository("personal", &workspace_built_with(profile)),
        ])
        .unwrap_or_else(|refusal| panic!("{refusal}"))
        .workspaces
        .len()
    };

    assert_eq!(
        (
            kept_beside_one_naming_none("release"),
            kept_beside_one_naming_none("cloud")
        ),
        (1, 2)
    );
}

#[test]
fn members_of_a_workspace_declared_with_and_without_an_estate_claim_alike() {
    let reading = crate::machine::workspace_reading::WorkspaceReading {
        revision: git_names::Commit::try_from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c")
            .expect("a full commit"),
        members: BTreeMap::from([(
            PackageName::try_from("claude-session").expect("a package name"),
            crate::machine::workspace_reading::MemberReading {
                directory: PathBuf::from("tools/claude-session"),
                desired: crate::machine::workspace_reading::tests::an_empty_crates_fingerprint(),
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

    let claims =
        crate::convergence::resolve::reject_conflicting_claims(&members, Path::new(HOME_DIRECTORY));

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

    let binary = other_than_what_every_change_set_carries(&desired_state)
        .into_iter()
        .find(|resource| resource.kind() == ResourceKind::Application)
        .expect("the personal configuration declared a released binary");
    assert_eq!(
        binary.identity(Path::new(HOME_DIRECTORY)),
        Some(Identity::InstalledBinary(
            configuration::BinaryName::try_from("rg").expect("a binary name")
        ))
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GitHubRead {
    Clone,
    ReleasedBinary,
    InstallersRelease,
}

impl GitHubRead {
    const EVERY: [Self; 3] = [Self::Clone, Self::ReleasedBinary, Self::InstallersRelease];

    fn of_a_repository_owned_by(self, owner: &str) -> String {
        let resource = match self {
            Self::Clone => format!(
                r#"{{ "kind": "repository", "owner": "{owner}", "repository": "tooling" }}"#
            ),
            Self::ReleasedBinary => format!(
                r#"{{ "kind": "application", "shape": "released_binary",
                      "repository": {{ "owner": "{owner}", "repository": "tooling" }},
                      "asset": {{ "match": "ends_with", "value": ".zip" }},
                      "entry": "tooling", "version_word": 2 }}"#
            ),
            Self::InstallersRelease => format!(
                r#"{{ "kind": "application", "shape": "installer", "name": "tooling",
                      "source": {{ "source": "git_hub_release", "owner": "{owner}",
                                   "repository": "tooling",
                                   "asset": {{ "match": "ends_with", "value": ".exe" }} }},
                      "presence_check": {{ "check": "command_on_path", "command": "tooling" }} }}"#
            ),
        };
        format!(r#""resources": [{resource}]"#)
    }
}

fn read_of_tooling(configuration: ResolvedConfiguration) -> ResolvedResource {
    let desired_state = merged(vec![configuration]).unwrap_or_else(|refusal| panic!("{refusal}"));
    other_than_what_every_change_set_carries(&desired_state)
        .into_iter()
        .find(|resource| match resource.declared() {
            Resource::Repository(clone) => {
                clone.repository.repository == RepositoryName::from("tooling")
            }
            Resource::Application(_) => true,
            _ => false,
        })
        .cloned()
        .expect("the configuration declared the read")
}

fn directory_asked_from(read: &ResolvedResource, asked_of: &str) -> PathBuf {
    let origin = read
        .configuration_origin()
        .expect("a configuration declared it");
    origin
        .directory_asked_from(&owner(asked_of))
        .as_path()
        .to_path_buf()
}

fn reached_as(read: &ResolvedResource) -> Option<(String, Reach)> {
    match read.reads_github_as() {
        Some(ReadAnswer::As(reached)) => {
            Some((reached.account().to_string(), reached.reach().clone()))
        }
        Some(ReadAnswer::Anonymous) => None,
        None => panic!("{read} reads GitHub"),
    }
}

#[test]
fn a_read_of_an_estates_owner_is_asked_from_that_estates_root_whichever_estate_declares_it() {
    for kind in GitHubRead::EVERY {
        let read = read_of_tooling(declaring_the_personal_estate(
            &kind.of_a_repository_owned_by("Employer"),
        ));

        assert_eq!(
            (directory_asked_from(&read, "Employer"), reached_as(&read),),
            (
                Path::new(REPOSITORIES_ROOT).join("work"),
                Some(("Employer".to_owned(), Reach::OwnersEstate(estate("work")))),
            ),
            "{kind:?}"
        );
    }
}

#[test]
fn a_read_of_an_owner_in_no_estate_is_asked_from_the_root_of_the_estate_declaring_it() {
    for kind in GitHubRead::EVERY {
        let read = read_of_tooling(declaring_the_personal_estate(
            &kind.of_a_repository_owned_by("Vendor"),
        ));

        assert_eq!(
            (directory_asked_from(&read, "Vendor"), reached_as(&read)),
            (
                Path::new(REPOSITORIES_ROOT).join("personal"),
                Some((
                    "Alice".to_owned(),
                    Reach::DirectorysEstate(estate("personal"))
                )),
            ),
            "{kind:?}"
        );
    }
}

#[test]
fn a_release_whose_owner_and_configuration_are_in_no_estate_is_read_anonymously() {
    for kind in [GitHubRead::ReleasedBinary, GitHubRead::InstallersRelease] {
        let read = read_of_tooling(read_from_the_dotfiles_repository(
            "everywhere",
            &kind.of_a_repository_owned_by("Vendor"),
        ));

        assert_eq!(
            (directory_asked_from(&read, "Vendor"), reached_as(&read)),
            (PathBuf::from(REPOSITORIES_ROOT), None),
            "{kind:?}"
        );
    }
}

#[test]
fn the_configurators_own_release_is_read_anonymously_where_an_estates_configuration_declares_it() {
    let own = currency::own_release_repository();
    let read = read_of_tooling(declaring_the_personal_estate(&format!(
        r#""resources": [{{ "kind": "application", "shape": "released_binary",
             "repository": {{ "owner": "{}", "repository": "{}" }},
             "asset": {{ "match": "ends_with", "value": ".zip" }},
             "entry": "tooling", "version_word": 2 }}]"#,
        own.owner, own.repository
    )));

    assert_eq!(reached_as(&read), None);
}

#[test]
fn an_owner_in_another_capitalisation_is_reached_as_its_estates_account() {
    let read = read_of_tooling(read_from_the_dotfiles_repository(
        "everywhere",
        &GitHubRead::Clone.of_a_repository_owned_by("eMPLOYER"),
    ));

    assert_eq!(
        reached_as(&read),
        Some(("Employer".to_owned(), Reach::OwnersEstate(estate("work"))))
    );
}

#[test]
fn a_release_declared_with_and_without_an_estate_is_one_resource() {
    let declared = GitHubRead::ReleasedBinary.of_a_repository_owned_by("Vendor");
    let desired_state = merged(vec![
        read_from_a_checkout("everywhere", &declared),
        declaring_the_personal_estate_from_a_checkout(&declared),
    ])
    .unwrap_or_else(|refusal| panic!("{refusal}"));

    let declared_applications = other_than_what_every_change_set_carries(&desired_state)
        .into_iter()
        .filter(|resource| resource.kind() == ResourceKind::Application)
        .count();
    assert_eq!(declared_applications, 1);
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
fn the_programs_own_resources_take_the_runs_origin_holding_no_files_and_placing_no_clone() {
    let desired_state = merged(vec![read_from_the_dotfiles_repository("personal", EMPTY)]).unwrap();

    let own = [
        Identity::InstalledBinary(currency::own_currency().installed_name()),
        Identity::SearchPathEntry(SearchPathDirectory::ToolBinaries),
        Identity::SearchPathEntry(SearchPathDirectory::Prerequisites),
        Identity::MachineManifest,
    ]
    .map(|identity| {
        desired_state
            .resources
            .iter()
            .find(|resource| {
                resource.identity(Path::new(HOME_DIRECTORY)).as_ref() == Some(&identity)
            })
            .unwrap_or_else(|| panic!("the change set carries {identity}"))
    });

    assert!(
        own.iter().all(|resource| resource.is_the_runs()
            && resource.files_root().is_none()
            && resource.clone_directory(&dotfiles()).is_none()),
        "{own:?}"
    );
}
