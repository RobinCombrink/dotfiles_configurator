#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use declarations::named_repository;
use dotfiles_configurator::{
    configuration_source::{AbsoluteDirectory, ConfigurationSource},
    confirmation::Asking,
    machine::ReadMachine,
    prerequisite::{SIGN_IN_DEADLINE, SignInFailure, SignInStanding, SignInUnmet, gh_within},
    source_reader::{SourceReader, SourceReaderUnmet, source_reader},
};
use estates::Account;
use fake_machine::{FakeMachine, ScriptedSignIn};
use machine_manifest_document::EstateName;

fn account(spelled: &str) -> Account {
    Account::try_from(spelled).expect("an account")
}

fn installing_estate(machine: &FakeMachine, named: &str, owner: &str, account: &str) {
    let estates = machine.home_directory().join(".dotconfig").join("estates");
    let folder = estates.join(named);
    machine.holds_path(&estates);
    machine.holds_path(&folder);
    machine.holds_text_file(
        &folder.join("estate.json"),
        &serde_json::json!({
            "owners": { owner: { "tracker": "github" } },
            "account": account,
        })
        .to_string(),
    );
    machine.holds_path(&gh_within(machine.home_directory()));
}

fn on_github(repository: &str) -> ConfigurationSource {
    ConfigurationSource::GitHubRepository {
        repository: named_repository(repository),
        directory: "config".to_owned(),
    }
}

fn reading(
    machine: &FakeMachine,
    source: &ConfigurationSource,
    asking: Asking,
) -> Result<SourceReader, SourceReaderUnmet> {
    source_reader(source, machine, asking, &mut |_| {})
}

fn estated_as(reader: &SourceReader) -> Option<(&EstateName, &Account)> {
    match reader {
        SourceReader::Estated { estate, reached } => Some((estate, reached.account())),
        SourceReader::Local | SourceReader::SignedIn(_) => None,
    }
}

#[test]
fn a_local_source_is_read_needing_no_credential() {
    let machine = FakeMachine::default();
    let source = ConfigurationSource::LocalDirectory(
        AbsoluteDirectory::of(machine.home_directory().join("checkout")).expect("absolute"),
    );

    let reader = reading(&machine, &source, Asking::Impossible).unwrap();

    assert_eq!(reader, SourceReader::Local);
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_source_whose_owner_is_in_an_installed_estate_is_read_as_that_estates_held_account() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Held);

    let reader = reading(&machine, &on_github("employer/config"), Asking::Impossible).unwrap();

    assert_eq!(
        estated_as(&reader),
        Some((
            &EstateName::try_from("work").unwrap(),
            &account("employer-login")
        ))
    );
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn an_estated_source_whose_account_gh_holds_expired_is_read_after_signing_it_in() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Expired);
    machine.signs_in(ScriptedSignIn::As("employer-login".to_owned()));

    let reader = reading(&machine, &on_github("Employer/config"), Asking::Possible).unwrap();

    assert_eq!(
        estated_as(&reader).map(|(_, account)| account.clone()),
        Some(account("employer-login"))
    );
    assert_eq!(
        machine.sign_in_attempts(),
        vec![(account("employer-login"), SIGN_IN_DEADLINE)]
    );
}

#[test]
fn an_estated_source_needing_a_sign_in_on_a_run_that_cannot_ask_is_refused_naming_the_account() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");

    let refused = reading(&machine, &on_github("Employer/config"), Asking::Impossible);

    let Err(SourceReaderUnmet::SignIn(SignInUnmet::Failed(failure))) = refused else {
        panic!("a source needing a sign-in nobody could make was read: {refused:?}");
    };
    assert_eq!(
        failure,
        SignInFailure::NoOneToAsk {
            account: account("employer-login")
        }
    );
}

#[test]
fn a_source_whose_owner_is_in_no_installed_estate_is_unestated() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");

    let refused = reading(&machine, &on_github("Alice/dotfiles"), Asking::Possible);

    assert!(
        matches!(
            &refused,
            Err(SourceReaderUnmet::Unestated { repository })
                if *repository == named_repository("Alice/dotfiles")
        ),
        "{refused:?}"
    );
}
