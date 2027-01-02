use super::*;
use crate::test_support::{
    FILE_CONTENTS, FOLDER_LISTING, GitHubAnswering, HOME_DIRECTORY, github_answering,
    other_than_what_every_change_set_carries,
};
use crate::{desired_state::SourceLocation, machine::HeadUnread};
use configuration::{
    BUILD_GENERATION, Generation, GitCommit, Host, MachineClass, NotAGeneration,
    OLDEST_READABLE_GENERATION, Registration, Resource, WithinTheRepository,
};
use std::{env, fs::File, io::Write, sync::Arc};
use tempfile::TempDir;

const REPOSITORIES_ROOT: &str = if cfg!(windows) {
    r"C:\repositories"
} else {
    "/repositories"
};

fn rooted(directory: PathBuf) -> RepositoriesRoot {
    RepositoriesRoot::try_from(directory).expect("a rooted directory")
}

fn on_a_workstation(class: MachineClass) -> Labels {
    Labels {
        class,
        host: Host::Workstation,
    }
}

fn pinned(source: &ConfigurationSource) -> PinnedSource {
    let ConfigurationSource::LocalDirectory(directory) = source else {
        panic!("{source} is not read from this machine");
    };
    PinnedSource::in_a_checkout(directory).expect("a source inside a checkout")
}

fn pinned_in(directory: PathBuf) -> PinnedSource {
    pinned(&ConfigurationSource::LocalDirectory(absolute(directory)))
}

#[test]
fn a_local_source_resolves_its_files_root_by_walking_up_to_a_checkout() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();

    let source = pinned_in(checkout.join("config"));

    assert_eq!(
        source.location(),
        SourceLocation::Checkout(absolute(checkout.to_path_buf()))
    );
}

#[test]
fn a_local_source_named_up_through_a_checkout_inside_another_resolves_to_the_outer_one() {
    let temporary = temporary_checkout();
    let outer = temporary.path();
    let inner = outer.join("tools").join("inner");
    fs::create_dir_all(inner.join(".git")).unwrap();
    fs::create_dir_all(outer.join("tools").join("config")).unwrap();

    let source = pinned(&ConfigurationSource::named("local:../config", &absolute(inner)).unwrap());

    assert_eq!(
        source.location(),
        SourceLocation::Checkout(absolute(outer.to_path_buf()))
    );
}

#[test]
fn a_local_source_is_read_from_the_directory_its_parent_and_current_steps_lead_to() {
    let source = ConfigurationSource::named(
        "local:./../beside/./config",
        &absolute(where_alice_runs().join("checkout")),
    )
    .unwrap();

    assert_eq!(
        directory_read(source),
        where_alice_runs().join("beside").join("config")
    );
}

#[test]
fn a_local_source_stepping_above_the_root_stays_at_the_root() {
    let root = where_alice_runs()
        .ancestors()
        .last()
        .expect("an absolute path has a root")
        .to_path_buf();
    let steps_above_the_root = where_alice_runs().components().count() + 1;

    let source = ConfigurationSource::named(
        &format!("local:{}config", "../".repeat(steps_above_the_root)),
        &absolute(where_alice_runs()),
    )
    .unwrap();

    assert_eq!(directory_read(source), root.join("config"));
}

const HEAD: &str = "3bd27908c1a2b3c4d5e6f708192a3b4c5d6e7f80";

fn head() -> GitCommit {
    GitCommit::try_from(HEAD).expect("a full commit hash")
}

fn absolute(path: PathBuf) -> AbsoluteDirectory {
    AbsoluteDirectory::of(path).expect("a temporary directory is absolute")
}

fn where_alice_runs() -> PathBuf {
    env::temp_dir().join("where_alice_runs")
}

fn directory_read(source: ConfigurationSource) -> PathBuf {
    let ConfigurationSource::LocalDirectory(directory) = source else {
        panic!("expected a local directory, got {source}");
    };
    directory.as_ref().to_path_buf()
}

#[test]
fn a_local_source_named_relative_to_the_working_directory_is_read_from_under_it() {
    let source = ConfigurationSource::named("local:config", &absolute(where_alice_runs())).unwrap();

    assert_eq!(directory_read(source), where_alice_runs().join("config"));
}

#[test]
fn a_local_source_recorded_without_its_directory_in_full_is_refused_by_name() {
    let recorded = RecordedSource::from("local:config".to_owned());

    assert_eq!(
        ConfigurationSource::of_recorded(&recorded),
        Err(NotASource::RecordedWithoutItsDirectoryInFull(
            "local:config".to_owned()
        ))
    );
}

#[test]
fn an_editor_checks_every_configuration_file_against_the_committed_configuration_schema() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };

    let settings = read(&repository.join(".vscode").join("settings.json"));

    let [schema] = settings["json.schemas"].as_array().unwrap().as_slice() else {
        panic!("expected one schema, got {settings}");
    };
    assert_eq!(
        schema["fileMatch"],
        serde_json::json!([format!("**/*{CONFIGURATION_SUFFIX}")])
    );
    let checked_against = read(&repository.join(schema["url"].as_str().unwrap()));
    assert_eq!(checked_against["title"], "Configuration");
}

#[test]
fn a_local_source_named_in_full_is_read_where_it_names_whatever_the_working_directory() {
    let checkout = env::temp_dir().join("alices_checkout").join("config");

    let source = ConfigurationSource::named(
        &format!("local:{}", checkout.display()),
        &absolute(where_alice_runs()),
    )
    .unwrap();

    assert_eq!(directory_read(source), checkout);
}

#[cfg(windows)]
#[test]
fn a_local_source_named_relative_to_a_drive_is_refused() {
    assert_eq!(
        ConfigurationSource::named("local:D:config", &absolute(where_alice_runs())),
        Err(NotASource::RelativeToADrive {
            value: "local:D:config".to_owned(),
            working_directory: absolute(where_alice_runs()),
        })
    );
}

fn refusing(unreadable: Vec<Unreadable>) -> LoadFailure {
    LoadFailure::Unreadable(
        Refusal::of(unreadable).expect("at least one configuration could not be read"),
    )
}

#[test]
fn a_configuration_needing_a_newer_build_sends_this_one_looking_for_its_own_release() {
    let refusal = refusing(vec![Unreadable::TooNew {
        source: ConfigurationName::from("everywhere.dotconfig.json"),
        required: BUILD_GENERATION.stepped_by(1),
        available: BUILD_GENERATION,
    }]);

    assert!(refusal.is_answered_by_a_newer_build());
}

#[test]
fn a_configuration_a_person_must_repair_is_not_answered_by_updating_this_build() {
    let refusal = refusing(vec![Unreadable::Malformed(anyhow!(
        "everywhere.dotconfig.json is not valid JSON"
    ))]);

    assert!(!refusal.is_answered_by_a_newer_build());
}

#[test]
fn a_document_this_build_has_outgrown_is_not_answered_by_updating_this_build() {
    let refusal = refusing(vec![Unreadable::TooOld {
        source: ConfigurationName::from("everywhere.dotconfig.json"),
        stated: OLDEST_READABLE_GENERATION.stepped_by(-1),
        oldest_readable: OLDEST_READABLE_GENERATION,
    }]);

    assert!(!refusal.is_answered_by_a_newer_build());
}

#[test]
fn one_configuration_needing_a_newer_build_is_enough_to_go_looking_for_one() {
    let refusal = refusing(vec![
        Unreadable::Malformed(anyhow!("personal.dotconfig.json is not valid JSON")),
        Unreadable::TooNew {
            source: ConfigurationName::from("everywhere.dotconfig.json"),
            required: BUILD_GENERATION.stepped_by(1),
            available: BUILD_GENERATION,
        },
    ]);

    assert!(refusal.is_answered_by_a_newer_build());
}

async fn refused_as_unauthorised() -> octocrab::Error {
    use http_body_util::BodyExt;

    let body = http_body_util::Full::new(bytes::Bytes::from_static(
        br#"{ "message": "Bad credentials" }"#,
    ))
    .map_err(|never| match never {})
    .boxed();
    let response = http::Response::builder()
        .status(http::StatusCode::UNAUTHORIZED)
        .body(body)
        .expect("a response GitHub could have sent");

    octocrab::map_github_error(response)
        .await
        .expect_err("a 401 is a failure")
}

fn refusal_naming(failure: EnvironmentFailure) -> LoadFailure {
    refusal_of(vec![SourceFailure::Environment(failure)])
        .expect("a failure to read a source refuses the load")
}

#[tokio::test]
async fn a_source_github_refuses_to_authenticate_is_a_failure_of_the_environment() {
    let refusal = refusal_naming(EnvironmentFailure::GitHubFetch {
        path: "Alice/dotfiles/config".to_owned(),
        failure: refused_as_unauthorised().await,
    });

    let LoadFailure::Environment { .. } = refusal else {
        panic!("expected a failure of the environment, got {refusal:?}");
    };
}

#[tokio::test]
async fn a_source_github_refuses_to_authenticate_counts_as_no_unreadable_configuration() {
    let refusal = refusal_naming(EnvironmentFailure::GitHubFetch {
        path: "Alice/dotfiles/config".to_owned(),
        failure: refused_as_unauthorised().await,
    });

    assert!(refusal.unreadable().is_empty(), "{refusal}");
}

#[test]
fn a_configuration_whose_content_cannot_be_read_is_unreadable_rather_than_the_environments() {
    let refusal = refusal_of(vec![SourceFailure::Unreadable(Unreadable::Malformed(
        anyhow!("personal.dotconfig.json is not valid JSON"),
    ))])
    .expect("an unreadable configuration refuses the load");

    let LoadFailure::Unreadable(_) = refusal else {
        panic!("expected an unreadable configuration, got {refusal:?}");
    };
}

#[tokio::test]
async fn a_run_failing_in_the_environment_and_on_content_reports_each_source_with_its_cause() {
    let refusal = refusal_of(vec![
        SourceFailure::Environment(EnvironmentFailure::GitHubFetch {
            path: "Employer/dotfiles/config".to_owned(),
            failure: refused_as_unauthorised().await,
        }),
        SourceFailure::Unreadable(Unreadable::Malformed(anyhow!(
            "personal.dotconfig.json is not valid JSON"
        ))),
    ])
    .expect("both failures refuse the load");

    let LoadFailure::Environment {
        failures: EnvironmentFailures(failures),
        unreadable: Some(unreadable),
    } = refusal
    else {
        panic!("expected both failures to be kept, got {refusal:?}");
    };
    let [EnvironmentFailure::GitHubFetch { path, .. }] = failures.as_slice() else {
        panic!("expected one failed fetch, got {failures:?}");
    };
    assert_eq!(path, "Employer/dotfiles/config");
    assert!(
        matches!(unreadable.unreadable(), [Unreadable::Malformed(_)]),
        "{unreadable:?}"
    );
}

#[tokio::test]
async fn a_run_counts_only_the_configurations_whose_content_could_not_be_read() {
    let refusal = refusal_of(vec![
        SourceFailure::Environment(EnvironmentFailure::GitHubFetch {
            path: "Employer/dotfiles/config".to_owned(),
            failure: refused_as_unauthorised().await,
        }),
        SourceFailure::Unreadable(Unreadable::Malformed(anyhow!(
            "personal.dotconfig.json is not valid JSON"
        ))),
        SourceFailure::Unreadable(Unreadable::Malformed(anyhow!(
            "work.dotconfig.json is not valid JSON"
        ))),
    ])
    .expect("every failure refuses the load");

    assert_eq!(refusal.unreadable().len(), 2);
}

#[test]
fn a_failure_that_is_not_a_refusal_to_read_sends_this_build_looking_for_nothing() {
    let failure = LoadFailure::NoConfigurationFound(vec![ConfigurationSource::LocalDirectory(
        absolute(env::temp_dir().join("config")),
    )]);

    assert!(!failure.is_answered_by_a_newer_build());
}
#[test]
fn the_cause_of_each_refusal_survives_being_combined_with_the_others() {
    let refusal = Refusal::of(vec![
        Unreadable::Malformed(anyhow!("personal.dotconfig.json is not valid JSON")),
        Unreadable::TooNew {
            source: ConfigurationName::from("everywhere.dotconfig.json"),
            required: BUILD_GENERATION.stepped_by(1),
            available: BUILD_GENERATION,
        },
    ])
    .unwrap();

    let [_, needing_a_newer_build] = refusal.unreadable() else {
        panic!("expected both refusals to be kept");
    };

    let Unreadable::TooNew { required, .. } = needing_a_newer_build else {
        panic!("expected the build to still be named as the fault");
    };
    assert_eq!(*required, BUILD_GENERATION.stepped_by(1));
}

fn temporary_checkout() -> TempDir {
    let temporary = tempfile::tempdir().unwrap();
    fs::create_dir(temporary.path().join(".git")).unwrap();
    fs::create_dir(temporary.path().join("config")).unwrap();
    temporary
}

fn write_configuration(checkout: &Path, file_name: &str, applies_to: &str, resources: &str) {
    let slots = match applies_to {
        "everywhere" => r#""slots_per_bank": 2,"#,
        _ => "",
    };
    write_configuration_declaring(checkout, file_name, applies_to, slots, resources);
}

fn write_configuration_declaring(
    checkout: &Path,
    file_name: &str,
    applies_to: &str,
    slots: &str,
    resources: &str,
) {
    let applies_to = crate::seeders::selector_written(applies_to);
    let contents = format!(
        r#"{{
                "version": "{BUILD_GENERATION}",
                "applies_to": {applies_to},
                {slots}
                "resources": [{resources}]
            }}"#
    );
    let mut file = File::create(checkout.join("config").join(file_name)).unwrap();
    file.write_all(contents.as_bytes()).unwrap();
}

fn command(argument: &str) -> String {
    format!(r#"{{ "kind": "command", "shell": "bash", "args": ["{argument}"] }}"#)
}

async fn load_from(checkout: &Path, machine: MachineClass) -> Result<DesiredState, LoadFailure> {
    load_desired_state(
        &[pinned_in(checkout.join("config"))],
        on_a_workstation(machine),
        &rooted(PathBuf::from(REPOSITORIES_ROOT)),
        Path::new(HOME_DIRECTORY),
    )
    .await
}

fn rendered_other_than_what_every_change_set_carries(desired_state: &DesiredState) -> Vec<String> {
    other_than_what_every_change_set_carries(desired_state)
        .into_iter()
        .map(ToString::to_string)
        .collect()
}

#[tokio::test]
async fn a_directory_that_does_not_exist_is_a_failure_of_the_environment_naming_it() {
    let temporary = temporary_checkout();
    let missing = temporary.path().join("no").join("such").join("directory");
    let error = load_desired_state(
        &[pinned_in(missing.clone())],
        on_a_workstation(MachineClass::Personal),
        &rooted(PathBuf::from(REPOSITORIES_ROOT)),
        Path::new(HOME_DIRECTORY),
    )
    .await
    .unwrap_err();

    let LoadFailure::Environment {
        failures: EnvironmentFailures(failures),
        unreadable: None,
    } = error
    else {
        panic!("expected a failure of the environment, got {error:?}");
    };
    let [EnvironmentFailure::LocalRead { path, .. }] = failures.as_slice() else {
        panic!("expected one directory that could not be read, got {failures:?}");
    };
    assert_eq!(path, &missing);
}

#[cfg(windows)]
fn a_directory_not_spelled_in_utf8() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;

    Path::new(REPOSITORIES_ROOT).join(std::ffi::OsString::from_wide(&[0xD800]))
}

#[cfg(unix)]
fn a_directory_not_spelled_in_utf8() -> PathBuf {
    use std::os::unix::ffi::OsStringExt;

    Path::new(REPOSITORIES_ROOT).join(std::ffi::OsString::from_vec(vec![0xFF]))
}

#[cfg(windows)]
#[tokio::test]
async fn a_repositories_root_naming_no_drive_is_refused_at_load() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(checkout, "everywhere.dotconfig.json", "everywhere", "");

    let error = load_desired_state(
        &[pinned_in(checkout.join("config"))],
        on_a_workstation(MachineClass::Personal),
        &rooted(PathBuf::from("/repositories")),
        Path::new(HOME_DIRECTORY),
    )
    .await
    .unwrap_err();

    let LoadFailure::RepositoriesRoot(estates::DirectoryRefused::Relative(refused)) = &error else {
        panic!("expected the repositories root to be refused, got {error:?}");
    };
    assert_eq!(refused, Path::new("/repositories"));
}

#[tokio::test]
async fn a_manifest_that_cannot_be_written_out_is_refused_at_load() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(checkout, "everywhere.dotconfig.json", "everywhere", "");
    write_configuration(checkout, "personal.dotconfig.json", "personal", "");

    let error = load_desired_state(
        &[pinned_in(checkout.join("config"))],
        on_a_workstation(MachineClass::Personal),
        &rooted(a_directory_not_spelled_in_utf8()),
        Path::new(HOME_DIRECTORY),
    )
    .await
    .unwrap_err();

    let LoadFailure::Irreconcilable(Irreconcilable::UnrenderableManifest(_)) = &error else {
        panic!("expected the manifest to be refused, got {error:?}");
    };
}

#[tokio::test]
async fn configurations_in_a_directory_are_read_in_a_stable_order() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(
        checkout,
        "b_second.dotconfig.json",
        "everywhere",
        &command("second"),
    );
    write_configuration(
        checkout,
        "a_first.dotconfig.json",
        "personal",
        &command("first"),
    );

    let desired_state = load_from(checkout, MachineClass::Personal).await.unwrap();

    assert_eq!(
        rendered_other_than_what_every_change_set_carries(&desired_state),
        vec!["command first".to_owned(), "command second".to_owned()]
    );
}

#[test]
fn an_entry_that_cannot_be_read_is_a_failure_beside_the_configurations_that_can() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(
        checkout,
        "readable.dotconfig.json",
        "personal",
        &command("first"),
    );
    let directory = checkout.join("config");
    let readable = directory.join("readable.dotconfig.json");

    let read = PinnedSource::read_from_entries(
        &directory,
        [
            Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            Ok(readable.clone()),
        ]
        .into_iter(),
    );

    let [
        Ok(configuration),
        Err(SourceFailure::Environment(EnvironmentFailure::LocalRead { path, failure })),
    ] = read.as_slice()
    else {
        panic!("expected one configuration and one failure, got {read:?}");
    };
    assert_eq!(
        configuration.name,
        ConfigurationName::from(readable.as_path())
    );
    assert_eq!(
        (path, failure.kind()),
        (&directory, io::ErrorKind::PermissionDenied)
    );
}

#[tokio::test]
async fn a_configuration_for_another_class_of_machine_is_left_out() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(
        checkout,
        "everywhere.dotconfig.json",
        "everywhere",
        &command("for every machine"),
    );
    write_configuration(
        checkout,
        "personal.dotconfig.json",
        "personal",
        &command("for a personal machine"),
    );
    write_configuration(
        checkout,
        "work.dotconfig.json",
        "work",
        &command("for a work machine"),
    );

    let desired_state = load_from(checkout, MachineClass::Personal).await.unwrap();

    assert!(
        !rendered_other_than_what_every_change_set_carries(&desired_state)
            .contains(&"command for a work machine".to_owned()),
        "{:?}",
        rendered_other_than_what_every_change_set_carries(&desired_state)
    );
}

#[tokio::test]
async fn a_file_without_the_configuration_suffix_is_not_read_at_all() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(
        checkout,
        "everywhere.dotconfig.json",
        "everywhere",
        &command("declared"),
    );
    write_configuration(
        checkout,
        "personal.dotconfig.json",
        "personal",
        &command("also declared"),
    );
    let mut readme = File::create(checkout.join("config").join("README.md")).unwrap();
    readme.write_all(b"These are the configurations.").unwrap();

    let desired_state = load_from(checkout, MachineClass::Personal).await.unwrap();

    assert_eq!(
        rendered_other_than_what_every_change_set_carries(&desired_state),
        vec![
            "command declared".to_owned(),
            "command also declared".to_owned()
        ]
    );
}

fn write_document(checkout: &Path, file_name: &str, document: &str) {
    fs::write(checkout.join("config").join(file_name), document).unwrap();
}

#[tokio::test]
async fn a_machine_nothing_applies_to_is_refused_rather_than_converged_against_nothing() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(
        checkout,
        "work.dotconfig.json",
        "work",
        &command("for a work machine"),
    );

    let refusal = load_from(checkout, MachineClass::Personal)
        .await
        .expect_err("no configuration applies to a personal machine");

    let LoadFailure::NoneAppliesTo(labels) = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(labels.class, MachineClass::Personal);
}

#[tokio::test]
async fn a_configuration_for_another_machine_is_refused_when_it_cannot_be_read() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(checkout, "everywhere.dotconfig.json", "everywhere", "");
    write_document(
        checkout,
        "work.dotconfig.json",
        r#"{ "version": "0.1.0", "applies_to": { "class": "work" }, "resources": [] }"#,
    );

    let refusal = load_from(checkout, MachineClass::Personal)
        .await
        .expect_err("the work configuration cannot be read");

    assert_eq!(
        stating_no_generation(&refusal),
        [(
            in_the_checkout(checkout, "work.dotconfig.json"),
            NotAGeneration::NotDigits("0.1.0".to_owned())
        )]
    );
}

fn in_the_checkout(checkout: &Path, file_name: &str) -> ConfigurationName {
    ConfigurationName::from(checkout.join("config").join(file_name).as_path())
}

fn stating_no_generation(refusal: &LoadFailure) -> Vec<(ConfigurationName, NotAGeneration)> {
    refusal
        .unreadable()
        .iter()
        .map(|unreadable| match unreadable {
            Unreadable::VersionNotAGeneration { source, refused } => {
                (source.clone(), refused.clone())
            }
            other => panic!("expected a version that is no generation, got {other:?}"),
        })
        .collect()
}

#[tokio::test]
async fn a_configuration_alice_can_read_is_refused_alongside_one_she_cannot() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(
        checkout,
        "everywhere.dotconfig.json",
        "everywhere",
        &command("declared"),
    );
    write_document(
        checkout,
        "personal.dotconfig.json",
        r#"{ "version": "0.1.0", "applies_to": { "class": "personal" }, "resources": [] }"#,
    );

    let refusal = load_from(checkout, MachineClass::Personal)
        .await
        .expect_err("one configuration of the two cannot be read");

    assert_eq!(
        stating_no_generation(&refusal),
        [(
            in_the_checkout(checkout, "personal.dotconfig.json"),
            NotAGeneration::NotDigits("0.1.0".to_owned())
        )]
    );
}

#[tokio::test]
async fn two_estates_with_no_owner_in_common_are_both_placed() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    for (estate, owners) in [
        ("personal", r#"{ "Alice": {} }"#),
        ("hobby", r#"{ "AliceHobbies": {}, "Bob": {} }"#),
    ] {
        let folder = checkout.join("estates").join(estate);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("estate.json"),
            format!(r#"{{ "owners": {owners}, "account": "Alice" }}"#),
        )
        .unwrap();
    }
    write_configuration_declaring(
        checkout,
        "everywhere.dotconfig.json",
        "everywhere",
        r#""slots_per_bank": 2,
           "estate": { "name": "personal", "folder": "estates/personal" },"#,
        "",
    );
    write_configuration_declaring(
        checkout,
        "personal.dotconfig.json",
        "personal",
        r#""estate": { "name": "hobby", "folder": "estates/hobby" },"#,
        "",
    );

    let desired_state = load_from(checkout, MachineClass::Personal).await.unwrap();

    assert_eq!(
        manifest_written_by(&desired_state)["estates"],
        serde_json::json!(["hobby", "personal"])
    );
}

#[tokio::test]
async fn a_source_holding_configurations_for_every_machine_and_for_work_loads() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    write_configuration(checkout, "everywhere.dotconfig.json", "everywhere", "");
    write_configuration(checkout, "work.dotconfig.json", "work", "");

    let loaded = load_from(checkout, MachineClass::Work).await;

    assert!(loaded.is_ok(), "{:?}", loaded.err());
}

#[tokio::test]
async fn a_configuration_in_the_superseded_format_is_rejected_by_file_name() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    let mut file = File::create(checkout.join("config").join("everywhere.dotconfig.json")).unwrap();
    file.write_all(br#"{ "version": "0.1.0", "clone_config": {}, "items": [] }"#)
        .unwrap();

    let error = load_from(checkout, MachineClass::Personal)
        .await
        .unwrap_err();

    assert_eq!(
        stating_no_generation(&error),
        [(
            in_the_checkout(checkout, "everywhere.dotconfig.json"),
            NotAGeneration::NotDigits("0.1.0".to_owned())
        )]
    );
}

fn personal_estate() -> EstateDeclaration {
    EstateDeclaration {
        name: configuration::EstateName::try_from("personal").unwrap(),
        folder: WithinTheRepository::try_from(PathBuf::from("estates/personal"))
            .expect("a folder within the repository"),
    }
}

fn keyed_owners(estate: &ReadEstate) -> Vec<&str> {
    estate
        .declares
        .owners()
        .iter()
        .map(github_owner::Owner::as_declared)
        .collect()
}

fn alices_dotfiles() -> GitHubRepository {
    GitHubRepository {
        owner: Owner::try_from("Alice").expect("an owner"),
        repository: RepositoryName::from("dotfiles"),
    }
}

#[test]
fn a_local_source_reads_an_estate_from_the_folder_in_its_checkout() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    fs::create_dir_all(checkout.join("estates").join("personal")).unwrap();
    let file = checkout
        .join("estates")
        .join("personal")
        .join("estate.json");
    fs::write(
        &file,
        r#"{ "owners": { "Alice": {}, "AliceTools": {} }, "account": "Alice" }"#,
    )
    .unwrap();

    let estate = estate_in_checkout(&personal_estate(), &absolute(checkout.to_path_buf())).unwrap();

    assert_eq!(keyed_owners(&estate), vec!["Alice", "AliceTools"]);
    assert_eq!(estate.file, EstateFileName::from(file.as_path()));
}

#[test]
fn an_estate_whose_folder_holds_no_estate_file_is_refused_naming_the_file() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    fs::create_dir_all(checkout.join("estates").join("personal")).unwrap();

    let failure =
        estate_in_checkout(&personal_estate(), &absolute(checkout.to_path_buf())).unwrap_err();

    let SourceFailure::Environment(EnvironmentFailure::LocalRead { path, .. }) = failure else {
        panic!("expected the estate file to be unreadable, got: {failure:?}");
    };
    assert_eq!(
        path,
        checkout
            .join("estates")
            .join("personal")
            .join("estate.json")
    );
}

#[test]
fn an_estate_whose_folder_is_absent_is_refused_naming_the_file() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();

    let failure =
        estate_in_checkout(&personal_estate(), &absolute(checkout.to_path_buf())).unwrap_err();

    let SourceFailure::Environment(EnvironmentFailure::LocalRead { path, .. }) = failure else {
        panic!("expected the estate file to be unreadable, got: {failure:?}");
    };
    assert_eq!(
        path,
        checkout
            .join("estates")
            .join("personal")
            .join("estate.json")
    );
}

fn pinned_through(github: &GitHubAnswering) -> SourceHead {
    SourceHead {
        at: head(),
        client: Arc::clone(&github.client),
    }
}

fn a_file_github_could_send(encoded: &str) -> String {
    let mut file: serde_json::Value =
        serde_json::from_str(FILE_CONTENTS).expect("a recorded file is JSON");
    file["content"] = encoded.into();
    file.to_string()
}

#[tokio::test]
async fn a_github_source_reads_an_estate_from_the_folder_in_its_repository() {
    let github = github_answering(
        "200 OK",
        a_file_github_could_send(
            "eyAib3duZXJzIjogeyAiQWxpY2UiOiB7fSwgIkFsaWNlVG9vbHMiOiB7fSB9LCAiYWNjb3VudCI6ICJBbGljZSIgfQ==",
        ),
    )
    .await;

    let estate = estate_on_github(
        &personal_estate(),
        &alices_dotfiles(),
        &pinned_through(&github),
    )
    .await
    .unwrap();

    assert_eq!(keyed_owners(&estate), vec!["Alice", "AliceTools"]);
    assert_eq!(
        estate.file,
        EstateFileName::from("Alice/dotfiles/estates/personal/estate.json".to_owned())
    );
}

#[tokio::test]
async fn a_github_source_reads_an_estate_at_the_commit_it_read_its_configurations_at() {
    let github = github_answering(
        "200 OK",
        a_file_github_could_send(
            "eyAib3duZXJzIjogeyAiQWxpY2UiOiB7fSB9LCAiYWNjb3VudCI6ICJBbGljZSIgfQ==",
        ),
    )
    .await;

    estate_on_github(
        &personal_estate(),
        &alices_dotfiles(),
        &pinned_through(&github),
    )
    .await
    .unwrap();

    assert_eq!(
        github.request_line.await.unwrap(),
        format!(
            "GET /repos/Alice/dotfiles/contents/estates/personal/estate.json?ref={HEAD} HTTP/1.1"
        )
    );
}

fn entry_github_could_list(path: &str, kind: &str) -> Content {
    let mut listing: serde_json::Value =
        serde_json::from_str(FOLDER_LISTING).expect("a recorded folder is JSON");
    let mut entry = listing[0].take();
    entry["name"] = path.rsplit('/').next().into();
    entry["path"] = path.into();
    entry["type"] = kind.into();
    serde_json::from_value(entry).expect("an entry GitHub could have listed")
}

#[test]
fn only_the_files_of_a_github_folder_named_as_configurations_are_read_in_a_stable_order() {
    let listed = vec![
        entry_github_could_list("config/work.dotconfig.json", "file"),
        entry_github_could_list("config/README.md", "file"),
        entry_github_could_list("config/folder.dotconfig.json", "dir"),
        entry_github_could_list("config/everywhere.dotconfig.json", "file"),
    ];

    assert_eq!(
        configurations_among(listed),
        [
            "config/everywhere.dotconfig.json",
            "config/work.dotconfig.json"
        ]
    );
}

fn fetched(path: &str, documents: Vec<Result<String>>) -> FetchedFile {
    FetchedFile {
        path: path.to_owned(),
        documents: Ok(documents),
    }
}

fn a_configuration_of_generation(generation: Generation) -> String {
    format!(r#"{{ "version": "{generation}", "applies_to": {{}}, "resources": [] }}"#)
}

#[test]
fn a_file_of_a_github_source_that_cannot_be_read_leaves_the_files_after_it_read() {
    let files = vec![
        FetchedFile {
            path: "config/unfetched.dotconfig.json".to_owned(),
            documents: Err(EnvironmentFailure::GitHubFetch {
                path: "config/unfetched.dotconfig.json".to_owned(),
                failure: octocrab::Error::Other {
                    source: Box::new(io::Error::other("the connection was reset")),
                    backtrace: std::backtrace::Backtrace::disabled(),
                },
            }),
        },
        fetched(
            "config/undecodable.dotconfig.json",
            vec![Err(anyhow!("GitHub carried no content for it"))],
        ),
        fetched(
            "config/unparsable.dotconfig.json",
            vec![Ok("not a configuration".to_owned())],
        ),
        fetched(
            "config/readable.dotconfig.json",
            vec![Ok(a_configuration_of_generation(BUILD_GENERATION))],
        ),
    ];

    let parsed = parsed_from_github(&alices_dotfiles(), files);

    let [
        Err(SourceFailure::Environment(EnvironmentFailure::GitHubFetch { .. })),
        Err(SourceFailure::Unreadable(_)),
        Err(SourceFailure::Unreadable(_)),
        Ok(readable),
    ] = parsed.as_slice()
    else {
        panic!("{parsed:?}");
    };
    assert_eq!(
        readable.name,
        ConfigurationName::from("Alice/dotfiles/config/readable.dotconfig.json".to_owned())
    );
}

fn pending_for(generation: Generation, written: Written) -> Pending {
    let name = everywhere_on_github();
    let reading = parse_configuration(&a_configuration_of_generation(generation), &name).unwrap();
    Pending::of(&name, &reading, written).unwrap()
}

fn everywhere_on_github() -> ConfigurationName {
    ConfigurationName::from("Alice/dotfiles/config/everywhere.dotconfig.json".to_owned())
}

#[test]
fn a_configuration_its_source_cannot_rewrite_is_announced_rather_than_rewritten() {
    let pending = pending_for(OLDEST_READABLE_GENERATION, Written::OnGitHub);

    let Pending::Announcing(notice) = pending else {
        panic!("{pending:?}");
    };
    assert_eq!(
        notice,
        Notice::SourceCannotBeRewritten {
            source: everywhere_on_github(),
            from: OLDEST_READABLE_GENERATION,
        }
    );
}

#[test]
fn a_configuration_of_this_builds_generation_read_from_github_leaves_nothing_to_announce() {
    let pending = pending_for(BUILD_GENERATION, Written::OnGitHub);

    assert!(matches!(pending, Pending::Nothing), "{pending:?}");
}

fn estate_file_on_github() -> EstateFileName {
    EstateFileName::from("Alice/dotfiles/estates/personal/estate.json".to_owned())
}

fn an_estate_document() -> Result<String> {
    Ok(r#"{ "owners": { "Alice": {} }, "account": "Alice" }"#.to_owned())
}

#[test]
fn an_estate_path_github_answers_with_one_file_is_read_as_that_estate() {
    let estate = estate_answered_with(
        &personal_estate(),
        estate_file_on_github(),
        vec![an_estate_document()],
    )
    .unwrap();

    assert_eq!(keyed_owners(&estate), vec!["Alice"]);
}

#[test]
fn an_estate_path_github_answers_with_other_than_one_file_is_refused() {
    for documents in [vec![], vec![an_estate_document(), an_estate_document()]] {
        let answered = documents.len();

        let refused = estate_answered_with(&personal_estate(), estate_file_on_github(), documents);

        assert!(
            matches!(refused, Err(SourceFailure::Unreadable(_))),
            "{answered} files were taken as an estate: {refused:?}"
        );
    }
}

#[tokio::test]
async fn a_head_github_names_by_something_other_than_a_full_hash_is_refused() {
    let github = github_answering("200 OK", r#"{ "sha": "3bd2790" }"#.to_owned()).await;

    let failure = github::head_commit(&alices_dotfiles(), &github.client)
        .await
        .unwrap_err();

    assert!(
        matches!(&failure, HeadUnread::Unasked(detail) if detail.contains("40-character hash")),
        "{failure:?}"
    );
}

#[tokio::test]
async fn a_github_source_whose_estate_folder_holds_no_estate_file_names_the_file_it_could_not_read()
{
    let github = github_answering(
        "404 Not Found",
        r#"{ "message": "Not Found", "status": "404" }"#.to_owned(),
    )
    .await;

    let failure = estate_on_github(
        &personal_estate(),
        &alices_dotfiles(),
        &pinned_through(&github),
    )
    .await
    .unwrap_err();

    let SourceFailure::Environment(EnvironmentFailure::GitHubFetch { path, .. }) = failure else {
        panic!("expected the estate file to be unreadable, got: {failure:?}");
    };
    assert_eq!(path, "Alice/dotfiles/estates/personal/estate.json");
}

fn manifest_written_by(desired_state: &DesiredState) -> serde_json::Value {
    let document = desired_state
        .resources
        .iter()
        .find_map(|resource| match resource.declared() {
            Resource::Registration(Registration::MachineManifest(manifest)) => {
                Some(manifest.document())
            }
            _ => None,
        })
        .expect("every desired state carries the machine manifest");
    serde_json::from_str(document).expect("a manifest is JSON")
}

#[tokio::test]
async fn a_run_writes_a_version_2_manifest_naming_the_labels_it_was_given() {
    let temporary = temporary_checkout();
    let checkout = temporary.path();
    let estate = checkout.join("estates").join("personal");
    fs::create_dir_all(&estate).unwrap();
    fs::write(
        estate.join("estate.json"),
        r#"{ "owners": { "Alice": {} }, "account": "Alice" }"#,
    )
    .unwrap();
    write_configuration_declaring(
        checkout,
        "everywhere.dotconfig.json",
        "everywhere",
        r#""slots_per_bank": 3,
           "estate": { "name": "personal", "folder": "estates/personal" },"#,
        "",
    );
    let source = ConfigurationSource::LocalDirectory(absolute(checkout.join("config")));

    for (class, host, named) in [
        (
            MachineClass::Personal,
            Host::Workstation,
            serde_json::json!({ "class": "personal", "host": "workstation" }),
        ),
        (
            MachineClass::Work,
            Host::Cloud,
            serde_json::json!({ "class": "work", "host": "cloud" }),
        ),
    ] {
        let desired_state = load_desired_state(
            &[pinned(&source)],
            Labels { class, host },
            &rooted(PathBuf::from(REPOSITORIES_ROOT)),
            Path::new(HOME_DIRECTORY),
        )
        .await
        .unwrap();

        assert_eq!(
            manifest_written_by(&desired_state),
            serde_json::json!({
                "version": 2,
                "labels": named,
                "configuration_sources": [format!("local:{}", checkout.join("config").display())],
                "repositories_root": REPOSITORIES_ROOT,
                "estates": ["personal"],
                "slots_per_bank": 3
            })
        );
    }
}
