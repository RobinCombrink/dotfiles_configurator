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
    source_reader::{
        PlannedReaders, SourceReader, SourceReaderUnmet, readers_applying, readers_planning,
        source_reader,
    },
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
    reading_announced(machine, source, asking).0
}

fn reading_announced(
    machine: &FakeMachine,
    source: &ConfigurationSource,
    asking: Asking,
) -> (Result<SourceReader, SourceReaderUnmet>, Vec<String>) {
    let mut announced = Vec::new();
    let read = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(source_reader(source, machine, asking, &mut |line| {
            announced.push(line.to_owned());
        }));
    (read, announced)
}

fn signed_in_as(reader: &SourceReader) -> Option<&Account> {
    match reader {
        SourceReader::SignedIn(reached) => Some(reached.account()),
        SourceReader::Local | SourceReader::Estated { .. } => None,
    }
}

fn with_gh(machine: &FakeMachine) {
    machine.holds_path(&gh_within(machine.home_directory()));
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
fn a_source_no_estate_covers_reads_as_an_account_gh_holds_that_can_read_it() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.holds_a_sign_in(&account("cannot-read"), SignInStanding::Held);
    machine.holds_a_sign_in(&account("can-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "can-read");

    let reader =
        reading(&machine, &on_github("Alice/dotfiles"), Asking::Possible).expect("a reader");

    assert_eq!(signed_in_as(&reader), Some(&account("can-read")));
    assert!(machine.anyone_sign_in_attempts().is_empty());
}

#[test]
fn a_held_account_whose_sign_in_cannot_be_assessed_is_passed_over_for_one_that_can_read() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.holds_a_sign_in(&account("a-unassessable"), SignInStanding::Held);
    machine.cannot_assess_the_sign_in_of(&account("a-unassessable"));
    machine.holds_a_sign_in(&account("b-can-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "b-can-read");

    let reader =
        reading(&machine, &on_github("Alice/dotfiles"), Asking::Possible).expect("a reader");

    assert_eq!(signed_in_as(&reader), Some(&account("b-can-read")));
}

#[test]
fn a_held_account_github_cannot_be_asked_about_is_passed_over_for_one_that_can_read() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.holds_a_sign_in(&account("a-unasked"), SignInStanding::Held);
    machine.cannot_be_asked_whether("a-unasked", named_repository("Alice/dotfiles"));
    machine.holds_a_sign_in(&account("b-can-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "b-can-read");

    let reader =
        reading(&machine, &on_github("Alice/dotfiles"), Asking::Possible).expect("a reader");

    assert_eq!(signed_in_as(&reader), Some(&account("b-can-read")));
}

#[test]
fn github_failing_to_answer_for_the_only_held_account_is_reported_without_asking_for_another() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.holds_a_sign_in(&account("alice"), SignInStanding::Held);
    machine.cannot_be_asked_whether("alice", named_repository("Alice/dotfiles"));
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));

    let refused = reading(&machine, &on_github("Alice/dotfiles"), Asking::Possible);

    let Err(unmet) = refused else {
        panic!("a source GitHub could not be asked about was read");
    };
    assert!(
        matches!(&unmet, SourceReaderUnmet::HeadUnasked { account: asked, .. }
            if *asked == account("alice")),
        "{unmet:?}"
    );
    assert!(machine.anyone_sign_in_attempts().is_empty());
}

#[test]
fn a_source_no_held_account_can_read_asks_for_one_and_reads_as_whoever_signs_in() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.lets_read(named_repository("Alice/dotfiles"), "alice");
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));

    let (read, announced) =
        reading_announced(&machine, &on_github("Alice/dotfiles"), Asking::Possible);

    assert_eq!(
        signed_in_as(&read.expect("a reader")),
        Some(&account("alice"))
    );
    assert!(
        announced
            .iter()
            .any(|line| line == "Sign in to GitHub with an account that can read Alice/dotfiles"),
        "{announced:#?}"
    );
    assert_eq!(machine.anyone_sign_in_attempts(), vec![SIGN_IN_DEADLINE]);
}

#[test]
fn an_account_signed_in_that_cannot_read_the_source_is_reported_kept_and_asked_again() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.lets_read(named_repository("Alice/dotfiles"), "alice");
    machine.signs_in(ScriptedSignIn::As("someone-else".to_owned()));
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));

    let (read, announced) =
        reading_announced(&machine, &on_github("Alice/dotfiles"), Asking::Possible);

    assert_eq!(
        signed_in_as(&read.expect("a reader")),
        Some(&account("alice"))
    );
    assert!(
        announced
            .iter()
            .any(|line| line.contains("someone-else cannot read Alice/dotfiles")),
        "{announced:#?}"
    );
    assert_eq!(
        machine
            .sign_in_standing(
                &gh_within(machine.home_directory()),
                &account("someone-else")
            )
            .expect("a standing"),
        SignInStanding::Held
    );
    assert_eq!(machine.anyone_sign_in_attempts().len(), 2);
}

#[test]
fn a_run_that_cannot_ask_refuses_a_source_no_held_account_can_read_naming_it() {
    let machine = FakeMachine::default();
    with_gh(&machine);

    let refused = reading(&machine, &on_github("Alice/dotfiles"), Asking::Impossible);

    let Err(unmet) = refused else {
        panic!("a run that cannot ask read the source");
    };
    assert!(
        matches!(&unmet, SourceReaderUnmet::NoOneToAsk { repository }
            if *repository == named_repository("Alice/dotfiles")),
        "{unmet:?}"
    );
    assert!(unmet.to_string().contains("Alice/dotfiles"));
    assert!(machine.anyone_sign_in_attempts().is_empty());
}

#[test]
fn a_sign_in_for_a_source_that_runs_past_its_deadline_is_abandoned() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    machine.signs_in(ScriptedSignIn::OutOfTime);

    let refused = reading(&machine, &on_github("Alice/dotfiles"), Asking::Possible);

    assert!(
        matches!(&refused, Err(SourceReaderUnmet::Abandoned { repository })
            if *repository == named_repository("Alice/dotfiles")),
        "{refused:?}"
    );
}

fn on_a_runtime<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(work)
}

fn planning(machine: &FakeMachine, source: &ConfigurationSource) -> PlannedReaders {
    on_a_runtime(readers_planning(std::slice::from_ref(source), machine)).expect("a plan")
}

#[test]
fn a_plan_whose_source_no_held_account_can_read_reports_the_sign_in_and_signs_in_no_one() {
    let machine = FakeMachine::default();
    with_gh(&machine);

    let planned = planning(&machine, &on_github("Alice/dotfiles"));

    let PlannedReaders::SignInFirst(sign_ins) = planned else {
        panic!("the plan read a source no account can read");
    };
    assert_eq!(
        sign_ins,
        vec!["sign in an account that can read Alice/dotfiles".to_owned()]
    );
    assert!(machine.anyone_sign_in_attempts().is_empty());
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_plan_whose_estated_source_needs_its_account_signed_in_reports_that_sign_in() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Expired);

    let planned = planning(&machine, &on_github("Employer/configuration"));

    let PlannedReaders::SignInFirst(sign_ins) = planned else {
        panic!("the plan read a source whose account is expired");
    };
    assert_eq!(sign_ins, vec!["sign in employer-login".to_owned()]);
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn the_source_phase_hands_each_github_source_a_client_as_its_readers_account() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Held);
    let source = on_github("Employer/configuration");

    let readers = on_a_runtime(readers_applying(
        std::slice::from_ref(&source),
        &machine,
        Asking::Impossible,
        &mut |_| {},
    ))
    .expect("the source phase");

    assert!(
        readers
            .client(&named_repository("Employer/configuration"))
            .is_some()
    );
    assert_eq!(machine.reading_clients(), vec![account("employer-login")]);
}

#[test]
fn the_source_phase_hands_a_local_source_no_client() {
    let machine = FakeMachine::default();
    let local = ConfigurationSource::LocalDirectory(
        AbsoluteDirectory::of(machine.home_directory().join("config")).expect("absolute"),
    );

    on_a_runtime(readers_applying(
        std::slice::from_ref(&local),
        &machine,
        Asking::Impossible,
        &mut |_| {},
    ))
    .expect("the source phase");

    assert!(machine.reading_clients().is_empty());
}
