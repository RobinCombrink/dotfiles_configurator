// ADR 0026
use {
    crate::{declarations::Reporting, fake_machine::FakeMachine},
    configuration::{
        BUILD_GENERATION, Host, Labels, MachineClass, Migration, OLDEST_READABLE_GENERATION,
    },
    dotfiles_configurator::{
        configuration_source::{
            AbsoluteDirectory, ConfigurationSource, LoadFailure, load_desired_state,
        },
        convergence::plan,
        desired_state::DesiredState,
        machine::local::rewrite_unless_edited,
        reporting::RunKind,
        source_reader::SourceReaders,
    },
    std::{
        env, fs,
        path::{Path, PathBuf},
        process,
    },
};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn a_checkout_holding(name: &str, documents: &[(&str, String)]) -> PathBuf {
    let checkout = env::temp_dir()
        .join("dotfiles_migration_tests")
        .join(process::id().to_string())
        .join(name);
    let _ = fs::remove_dir_all(&checkout);
    fs::create_dir_all(checkout.join(".git")).unwrap();
    fs::create_dir_all(checkout.join("config")).unwrap();

    for (file_name, contents) in documents {
        fs::write(checkout.join("config").join(file_name), contents).unwrap();
    }
    an_estate_keying(&checkout, r#"{ "Alice": {}, "AliceTools": {} }"#);
    checkout
}

fn an_estate_keying(checkout: &Path, owners: &str) {
    let folder = checkout.join("estates").join("personal");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("estate.json"),
        format!(r#"{{ "owners": {owners}, "account": "Alice" }}"#),
    )
    .unwrap();
}

fn a_readable_set(personal: String) -> Vec<(&'static str, String)> {
    let everywhere = format!(
        r#"{{ "version": "{BUILD_GENERATION}", "applies_to": {{}},
           "resources": [] }}"#
    );
    vec![
        ("everywhere.dotconfig.json", everywhere),
        ("personal.dotconfig.json", personal),
    ]
}

fn personal_document(checkout: &Path) -> String {
    fs::read_to_string(checkout.join("config").join("personal.dotconfig.json")).unwrap()
}

async fn attempt_to_load(checkout: &Path) -> Result<DesiredState, LoadFailure> {
    load_desired_state(
        &[ConfigurationSource::LocalDirectory(
            AbsoluteDirectory::of(checkout.join("config"))
                .expect("a temporary directory is absolute"),
        )],
        Labels {
            class: MachineClass::Personal,
            host: Host::Workstation,
        },
        &crate::fake_machine::repositories_root(),
        &crate::fake_machine::home_directory_path(),
        &SourceReaders::local(),
    )
    .await
}

async fn load(checkout: &Path) -> DesiredState {
    attempt_to_load(checkout).await.unwrap()
}

fn rewrite_all(migrations: &[Migration]) {
    for migration in migrations {
        rewrite_unless_edited(migration).unwrap();
    }
}

#[tokio::test]
async fn a_document_edited_after_it_was_read_keeps_the_edit_and_the_refusal_names_it() {
    let documents = a_readable_set(fixture("generation_15.dotconfig.json"));
    let checkout = a_checkout_holding("edited_document", &documents);
    let path = checkout.join("config").join("personal.dotconfig.json");
    let edited = format!("{}\n", personal_document(&checkout));

    let desired_state = load(&checkout).await;
    fs::write(&path, &edited).unwrap();
    let refusal = rewrite_unless_edited(&desired_state.migrations[0]).unwrap_err();

    assert_eq!(personal_document(&checkout), edited);
    assert!(
        refusal.to_string().contains(&path.display().to_string()),
        "{refusal}"
    );
}

#[tokio::test]
async fn a_generation_15_document_is_rewritten_as_the_generation_16_document_beside_it() {
    let documents = a_readable_set(fixture("generation_15.dotconfig.json"));
    let checkout = a_checkout_holding("rewritten_document", &documents);

    let desired_state = load(&checkout).await;
    rewrite_all(&desired_state.migrations);

    assert_eq!(
        personal_document(&checkout),
        fixture("generation_16.dotconfig.json")
    );
}

#[tokio::test]
async fn a_generation_15_document_reports_one_migration_naming_the_generation_it_came_from() {
    let documents = a_readable_set(fixture("generation_15.dotconfig.json"));
    let checkout = a_checkout_holding("reported_migration", &documents);

    let desired_state = load(&checkout).await;

    let [migration] = &desired_state.migrations[..] else {
        panic!("expected one migration, got {:?}", desired_state.migrations);
    };
    let reported = migration.to_string();
    assert!(
        reported.contains(&format!("generation {OLDEST_READABLE_GENERATION}"))
            && reported.contains(&format!("generation {BUILD_GENERATION}")),
        "{reported}"
    );
}

#[tokio::test]
async fn planning_reports_a_pending_migration_and_leaves_the_document_as_it_was() {
    let documents = a_readable_set(fixture("generation_15.dotconfig.json"));
    let checkout = a_checkout_holding("plan_rewrites_nothing", &documents);
    let before = personal_document(&checkout);

    let desired_state = load(&checkout).await;
    let (change_set, _) = plan(
        &desired_state,
        &FakeMachine::default(),
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .unwrap();

    assert_eq!(change_set.migrations.len(), 1);
    assert_eq!(personal_document(&checkout), before);
}

#[tokio::test]
async fn a_document_already_at_this_generation_leaves_nothing_to_migrate() {
    let documents = a_readable_set(fixture("generation_16.dotconfig.json"));
    let checkout = a_checkout_holding("nothing_to_migrate", &documents);

    let desired_state = load(&checkout).await;

    assert!(desired_state.migrations.is_empty());
}

#[tokio::test]
async fn a_document_rewritten_once_is_read_as_the_same_desired_state_and_migrated_no_further() {
    let documents = a_readable_set(fixture("generation_15.dotconfig.json"));
    let checkout = a_checkout_holding("read_back_migrated", &documents);

    let before_the_rewrite = load(&checkout).await;
    rewrite_all(&before_the_rewrite.migrations);
    let after_the_rewrite = load(&checkout).await;

    assert_eq!(before_the_rewrite.resources, after_the_rewrite.resources);
    assert_eq!(before_the_rewrite.workspaces, after_the_rewrite.workspaces);
    assert_eq!(before_the_rewrite.notices, after_the_rewrite.notices);
    assert!(after_the_rewrite.migrations.is_empty());
}
