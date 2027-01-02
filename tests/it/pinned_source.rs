use crate::{
    declarations::{named_repository, on_a_runtime},
    fake_machine::{FakeMachine, ScriptedSignIn},
};
use dotfiles_configurator::{
    configuration_source::{AbsoluteDirectory, ConfigurationSource},
    confirmation::Asking,
    desired_state::SourceLocation,
    machine::ReadMachine,
    pinned_source::{
        AwaitedReader, AwaitedSignIn, HeadUnasked, PinnedSource, PlannedSources, SourceUnpinned,
        SourcesUnpinned, pinned_applying, pinned_planning,
    },
    prerequisite::{
        AsAReaderOf, SIGN_IN_DEADLINE, SignInAnnouncement, SignInCheck, SignInStanding,
    },
};
use estates::{Account, Announcement, Assessment, SignInRefused};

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
    machine.holds_gh();
}

fn on_github(repository: &str) -> ConfigurationSource {
    ConfigurationSource::GitHubRepository {
        repository: named_repository(repository),
        directory: "config".to_owned(),
    }
}

fn beneath(directory: &tempfile::TempDir, named: &str) -> ConfigurationSource {
    ConfigurationSource::LocalDirectory(
        AbsoluteDirectory::of(directory.path().join(named)).expect("absolute"),
    )
}

fn awaiting(repository: &str, reader: AwaitedReader) -> AwaitedSignIn {
    AwaitedSignIn {
        repository: named_repository(repository),
        directory: "config".to_owned(),
        reader,
    }
}

fn asking_for_a_reader_of(repository: &str) -> SignInAnnouncement {
    SignInAnnouncement::ForAReader(Announcement::SignIn {
        wanted: AsAReaderOf::from(named_repository(repository)),
        within: SIGN_IN_DEADLINE,
    })
}

fn applying_announced(
    machine: &FakeMachine,
    sources: &[ConfigurationSource],
    asking: Asking,
) -> (
    Result<Vec<PinnedSource>, SourcesUnpinned>,
    Vec<SignInAnnouncement>,
) {
    let mut announced = Vec::new();
    let pinned = on_a_runtime(pinned_applying(
        sources,
        machine,
        &mut SignInCheck::made_on(machine),
        asking,
        &mut |announcement| announced.push(announcement),
    ));
    (pinned, announced)
}

fn applying(
    machine: &FakeMachine,
    source: ConfigurationSource,
    asking: Asking,
) -> Result<Vec<PinnedSource>, SourcesUnpinned> {
    applying_announced(machine, &[source], asking).0
}

fn planning(machine: &FakeMachine, sources: &[ConfigurationSource]) -> PlannedSources {
    on_a_runtime(pinned_planning(
        sources,
        machine,
        &mut SignInCheck::made_on(machine),
    ))
    .expect("a plan")
}

fn sign_ins_planned(machine: &FakeMachine, source: ConfigurationSource) -> Vec<AwaitedSignIn> {
    match planning(machine, &[source]) {
        PlannedSources::SignInFirst(awaited) => awaited,
        PlannedSources::Pinned(sources) => panic!("the plan pinned {sources:?}"),
    }
}

#[test]
fn a_local_source_is_pinned_needing_no_credential() {
    let machine = FakeMachine::default();
    let checkout = tempfile::tempdir().unwrap();
    std::fs::create_dir(checkout.path().join(".git")).unwrap();
    let source = beneath(&checkout, "config");

    let pinned = applying(&machine, source.clone(), Asking::Impossible).unwrap();

    assert_eq!(
        pinned.iter().map(PinnedSource::named).collect::<Vec<_>>(),
        [source]
    );
    assert!(machine.reading_clients().is_empty());
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_source_whose_owner_is_in_an_installed_estate_is_read_as_that_estates_held_account() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("another-reader"), SignInStanding::Held);
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Held);
    machine.lets_read(named_repository("employer/config"), "another-reader");
    machine.lets_read(named_repository("employer/config"), "employer-login");

    applying(&machine, on_github("employer/config"), Asking::Impossible).unwrap();

    assert_eq!(machine.reading_clients(), [account("employer-login")]);
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_github_source_takes_its_files_from_the_repository_it_names() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.holds_a_sign_in(&account("alice"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "alice");

    let pinned = applying(&machine, on_github("Alice/dotfiles"), Asking::Impossible).unwrap();

    assert_eq!(
        pinned
            .iter()
            .map(PinnedSource::location)
            .collect::<Vec<_>>(),
        [SourceLocation::Repository(named_repository(
            "Alice/dotfiles"
        ))]
    );
}

#[test]
fn an_estates_account_that_cannot_read_its_source_is_refused_naming_both() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Held);

    let unpinned = applying(&machine, on_github("Employer/config"), Asking::Possible).unwrap_err();

    assert!(
        matches!(
            unpinned.each(),
            [SourceUnpinned::Unreadable { repository, account: refused, .. }]
                if *repository == named_repository("Employer/config")
                    && *refused == account("employer-login")
        ),
        "{unpinned:?}"
    );
}

#[test]
fn an_estated_source_whose_account_gh_holds_expired_is_read_after_signing_it_in() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Expired);
    machine.lets_read(named_repository("Employer/config"), "employer-login");
    machine.signs_in(ScriptedSignIn::As("employer-login".to_owned()));

    applying(&machine, on_github("Employer/config"), Asking::Possible).unwrap();

    assert_eq!(machine.reading_clients(), [account("employer-login")]);
    assert_eq!(machine.sign_in_attempts(), [SIGN_IN_DEADLINE]);
}

#[test]
fn an_account_signed_in_for_one_source_is_not_asked_for_again_by_the_next() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.lets_read(named_repository("Employer/config"), "employer-login");
    machine.lets_read(named_repository("Employer/tools"), "employer-login");
    machine.signs_in(ScriptedSignIn::As("employer-login".to_owned()));

    let (pinned, _) = applying_announced(
        &machine,
        &[on_github("Employer/config"), on_github("Employer/tools")],
        Asking::Possible,
    );

    assert_eq!(
        pinned
            .unwrap()
            .iter()
            .map(PinnedSource::named)
            .collect::<Vec<_>>(),
        [on_github("Employer/config"), on_github("Employer/tools")]
    );
    assert_eq!(machine.sign_in_attempts().len(), 1);
}

#[test]
fn a_source_no_estate_covers_reads_as_an_account_gh_holds_that_can_read_it() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.holds_a_sign_in(&account("cannot-read"), SignInStanding::Held);
    machine.holds_a_sign_in(&account("can-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "can-read");

    applying(&machine, on_github("Alice/dotfiles"), Asking::Possible).unwrap();

    assert_eq!(machine.reading_clients(), [account("can-read")]);
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_held_account_whose_sign_in_cannot_be_assessed_is_passed_over_for_one_that_can_read() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.holds_a_sign_in(&account("a-unassessable"), SignInStanding::Held);
    machine.cannot_assess_the_sign_in_of(&account("a-unassessable"));
    machine.holds_a_sign_in(&account("b-can-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "b-can-read");

    applying(&machine, on_github("Alice/dotfiles"), Asking::Possible).unwrap();

    assert_eq!(machine.reading_clients(), [account("b-can-read")]);
}

#[test]
fn a_held_account_github_cannot_be_asked_about_is_passed_over_for_one_that_can_read() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.holds_a_sign_in(&account("a-unasked"), SignInStanding::Held);
    machine.cannot_be_asked_whether("a-unasked", named_repository("Alice/dotfiles"));
    machine.holds_a_sign_in(&account("b-can-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "b-can-read");

    applying(&machine, on_github("Alice/dotfiles"), Asking::Possible).unwrap();

    assert_eq!(machine.reading_clients(), [account("b-can-read")]);
}

#[test]
fn github_failing_to_answer_for_the_only_held_account_is_reported_without_asking_for_another() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.holds_a_sign_in(&account("alice"), SignInStanding::Held);
    machine.cannot_be_asked_whether("alice", named_repository("Alice/dotfiles"));
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));

    let unpinned = applying(&machine, on_github("Alice/dotfiles"), Asking::Possible).unwrap_err();

    assert!(
        matches!(
            unpinned.each(),
            [SourceUnpinned::HeadUnasked(HeadUnasked { account: asked, .. })] if *asked == account("alice")
        ),
        "{unpinned:?}"
    );
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_source_no_held_account_can_read_asks_for_one_and_reads_as_whoever_signs_in() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.holds_a_sign_in(&account("cannot-read"), SignInStanding::Held);
    machine.lets_read(named_repository("Alice/dotfiles"), "alice");
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));

    let (pinned, announced) =
        applying_announced(&machine, &[on_github("Alice/dotfiles")], Asking::Possible);

    pinned.unwrap();
    assert_eq!(machine.reading_clients(), [account("alice")]);
    assert_eq!(announced, [asking_for_a_reader_of("Alice/dotfiles")]);
    assert_eq!(machine.sign_in_attempts(), [SIGN_IN_DEADLINE]);
}

#[test]
fn an_account_signed_in_that_cannot_read_the_source_is_reported_kept_and_asked_again() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.lets_read(named_repository("Alice/dotfiles"), "alice");
    machine.signs_in(ScriptedSignIn::As("someone-else".to_owned()));
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));

    let (pinned, announced) =
        applying_announced(&machine, &[on_github("Alice/dotfiles")], Asking::Possible);

    pinned.unwrap();
    assert_eq!(machine.reading_clients(), [account("alice")]);
    let [
        first_asked,
        SignInAnnouncement::ForAReader(Announcement::AskingAgain { misfit, kept }),
        asked_again,
    ] = &announced[..]
    else {
        panic!("{announced:#?}");
    };
    let asking = asking_for_a_reader_of("Alice/dotfiles");
    assert_eq!([first_asked, asked_again], [&asking, &asking]);
    assert_eq!(
        (&misfit.account, &misfit.repository, kept),
        (
            &account("someone-else"),
            &named_repository("Alice/dotfiles"),
            &account("someone-else")
        )
    );
    assert!(matches!(
        machine.assess_sign_in(&account("someone-else")),
        Ok(Assessment::Held(_))
    ));
    assert_eq!(machine.sign_in_attempts().len(), 2);
}

#[test]
fn a_sign_in_for_a_source_that_runs_past_its_deadline_is_abandoned() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.signs_in(ScriptedSignIn::OutOfTime);

    let unpinned = applying(&machine, on_github("Alice/dotfiles"), Asking::Possible).unwrap_err();

    assert!(
        matches!(
            unpinned.each(),
            [SourceUnpinned::Unsigned {
                repository,
                reader: AwaitedReader::AnyoneWhoCanRead,
                refused: SignInRefused::OutOfTime { .. },
            }]
                if *repository == named_repository("Alice/dotfiles")
        ),
        "{unpinned:?}"
    );
}

#[test]
fn a_run_that_cannot_ask_refuses_every_source_needing_a_sign_in_and_signs_in_no_one() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");

    let (pinned, _) = applying_announced(
        &machine,
        &[on_github("Employer/config"), on_github("Alice/dotfiles")],
        Asking::Impossible,
    );

    let unpinned = pinned.unwrap_err();
    let [
        SourceUnpinned::NoOneToAsk(employers),
        SourceUnpinned::NoOneToAsk(alices),
    ] = unpinned.each()
    else {
        panic!("{unpinned:?}");
    };
    assert_eq!(
        [employers, alices],
        [
            &awaiting(
                "Employer/config",
                AwaitedReader::EstatesAccount(account("employer-login"))
            ),
            &awaiting("Alice/dotfiles", AwaitedReader::AnyoneWhoCanRead),
        ]
    );
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn every_local_source_outside_a_checkout_is_reported() {
    let machine = FakeMachine::default();
    let outside = tempfile::tempdir().unwrap();

    let unpinned = on_a_runtime(pinned_planning(
        &[beneath(&outside, "first"), beneath(&outside, "second")],
        &machine,
        &mut SignInCheck::made_on(&machine),
    ))
    .unwrap_err();

    assert!(
        matches!(
            unpinned.each(),
            [SourceUnpinned::OutsideACheckout(first), SourceUnpinned::OutsideACheckout(second)]
                if first.ends_with("first") && second.ends_with("second")
        ),
        "{unpinned:?}"
    );
}

#[test]
fn a_source_that_cannot_be_pinned_is_reported_before_anyone_is_asked_to_sign_in_for_another() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    machine.lets_read(named_repository("Alice/dotfiles"), "alice");
    machine.signs_in(ScriptedSignIn::As("alice".to_owned()));
    let outside = tempfile::tempdir().unwrap();

    let (pinned, _) = applying_announced(
        &machine,
        &[on_github("Alice/dotfiles"), beneath(&outside, "config")],
        Asking::Possible,
    );

    let unpinned = pinned.unwrap_err();
    assert!(
        matches!(unpinned.each(), [SourceUnpinned::OutsideACheckout(_)]),
        "{unpinned:?}"
    );
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_plan_whose_source_no_held_account_can_read_reports_the_sign_in() {
    let machine = FakeMachine::default();
    machine.holds_gh();

    let awaited = sign_ins_planned(&machine, on_github("Alice/dotfiles"));

    assert_eq!(
        awaited,
        [awaiting("Alice/dotfiles", AwaitedReader::AnyoneWhoCanRead)]
    );
}

#[test]
fn a_plan_whose_estated_source_needs_its_account_signed_in_reports_that_sign_in() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Expired);

    let awaited = sign_ins_planned(&machine, on_github("Employer/configuration"));

    assert_eq!(
        awaited,
        [awaiting(
            "Employer/configuration",
            AwaitedReader::EstatesAccount(account("employer-login"))
        )]
    );
}

#[test]
fn an_account_checked_when_the_run_starts_is_not_checked_again_for_its_sources() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "work", "Employer", "employer-login");
    machine.holds_a_sign_in(&account("employer-login"), SignInStanding::Held);
    machine.lets_read(named_repository("Employer/config"), "employer-login");
    machine.lets_read(named_repository("Employer/tools"), "employer-login");

    planning(
        &machine,
        &[on_github("Employer/config"), on_github("Employer/tools")],
    );

    assert_eq!(machine.sign_in_checks(), [account("employer-login")]);
}

fn breaking_an_installed_estate(machine: &FakeMachine) {
    installing_estate(machine, "work", "Employer", "not a login");
}

#[test]
fn a_github_source_is_refused_where_an_installed_estate_cannot_be_read() {
    let machine = FakeMachine::default();
    breaking_an_installed_estate(&machine);

    let unpinned = applying(&machine, on_github("Alice/dotfiles"), Asking::Possible).unwrap_err();

    assert!(
        matches!(unpinned.each(), [SourceUnpinned::EstatesUnread(_)]),
        "{unpinned:?}"
    );
}

#[test]
fn a_local_source_is_pinned_where_an_installed_estate_cannot_be_read() {
    let machine = FakeMachine::default();
    breaking_an_installed_estate(&machine);
    let checkout = tempfile::tempdir().unwrap();
    std::fs::create_dir(checkout.path().join(".git")).unwrap();
    let source = beneath(&checkout, "config");

    let pinned = applying(&machine, source.clone(), Asking::Impossible).unwrap();

    assert_eq!(
        pinned.iter().map(PinnedSource::named).collect::<Vec<_>>(),
        [source]
    );
}
