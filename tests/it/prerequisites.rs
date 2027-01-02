use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use crate::fake_machine::{FakeMachine, ScriptedSignIn};
use estates::{Account, Announcement, AnotherAccount, AsAccount, Assessment, SignInRefused};
use machine_manifest_document::EstateName;
use reqwest::Url;
use {
    configuration::Version,
    dotfiles_configurator::{
        confirmation::Asking,
        convergence::ChangeSet,
        ending::Convergence,
        machine::{
            ReadMachine,
            release_reading::{ReleaseAsset, ReleaseReading},
        },
        prerequisite::{
            EstateUnread, GhAbsent, PassSignIns, PrerequisiteUnmet, SIGN_IN_DEADLINE, SignIn,
            SignInAnnouncement, SignInCheck, SignInStanding, SignInStandings, SignInUnmet,
            SigningIn, UnassessedSignIn, UnsignedIn, gh_asset_for, gh_repository, gh_within,
            installed, present,
        },
    },
};

fn account(spelled: &str) -> Account {
    Account::try_from(spelled).expect("an account")
}

fn estate(named: &str) -> EstateName {
    EstateName::try_from(named).expect("an estate name")
}

fn estates_directory(machine: &FakeMachine) -> PathBuf {
    machine.home_directory().join(".dotconfig").join("estates")
}

fn installing_estate(machine: &FakeMachine, named: &str, account: &str) {
    let folder = estates_directory(machine).join(named);
    machine.holds_path(&estates_directory(machine));
    machine.holds_path(&folder);
    machine.holds_text_file(
        &folder.join("estate.json"),
        &serde_json::json!({
            "owners": { "sample-owner": { "tracker": "github" } },
            "account": account,
            "markdown_width": 100,
        })
        .to_string(),
    );
}

fn publishing_gh(machine: &FakeMachine) -> String {
    let pattern = gh_asset_for(std::env::consts::OS, std::env::consts::ARCH)
        .expect("gh ships for the platform the tests run on");
    let configuration::AssetPattern::EndsWith(suffix) = pattern else {
        panic!("gh's asset is matched by its ending");
    };
    let name = format!("gh_2.89.0{suffix}");
    machine.publish_release(
        gh_repository(),
        ReleaseReading {
            version: Version::try_from("2.89.0").expect("a version"),
            assets: vec![ReleaseAsset {
                name: name.clone(),
                download_url: Url::parse("https://example.invalid/gh").expect("a url"),
            }],
        },
    );
    name
}

fn standing_of_one_estate(standing: SignInStanding) -> SignInStandings {
    let machine = FakeMachine::default();
    installing_estate(&machine, "personal", "Sample-Person");
    machine.holds_a_sign_in(&account("sample-person"), standing);

    let standings = SignInCheck::made_on(&machine).standings();

    assert_eq!(
        standings,
        SignInStandings::Checked {
            sign_ins: vec![SignIn {
                estate: estate("personal"),
                account: account("Sample-Person"),
                standing,
            }],
            unassessed: Vec::new(),
        }
    );
    standings
}

#[test]
fn an_estate_whose_account_gh_holds_working_is_signed_in() {
    let standings = standing_of_one_estate(SignInStanding::Held);

    assert!(standings.are_all_held());
}

#[test]
fn an_estate_whose_account_gh_holds_expired_needs_a_sign_in() {
    let standings = standing_of_one_estate(SignInStanding::Expired);

    assert!(!standings.are_all_held());
}

#[test]
fn only_an_account_gh_holds_working_needs_no_sign_in() {
    assert_eq!(
        [
            SignInStanding::Held,
            SignInStanding::Expired,
            SignInStanding::Absent
        ]
        .map(SignInStanding::needs_a_sign_in),
        [false, true, true]
    );
}

#[test]
fn an_estate_whose_account_gh_does_not_hold_needs_a_sign_in() {
    let standings = standing_of_one_estate(SignInStanding::Absent);

    assert!(!standings.are_all_held());
}

#[test]
fn a_machine_without_gh_reports_where_gh_belongs() {
    let machine = FakeMachine::default();

    assert_eq!(
        present(&machine),
        Err(GhAbsent {
            gh: gh_within(machine.home_directory())
        })
    );
}

#[test]
fn a_machine_holding_gh_has_it_present() {
    let machine = FakeMachine::default();
    machine.holds_gh();

    assert_eq!(present(&machine), Ok(()));
}

#[test]
fn every_installed_estate_is_assessed_in_the_order_of_its_name() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    installing_estate(&machine, "work", "Sample-Employee");
    installing_estate(&machine, "personal", "Sample-Person");
    machine.holds_a_sign_in(&account("Sample-Employee"), SignInStanding::Held);

    let SignInStandings::Checked { sign_ins, .. } = SignInCheck::made_on(&machine).standings()
    else {
        panic!("readable estates went unchecked");
    };

    assert_eq!(
        sign_ins
            .iter()
            .map(|sign_in| (sign_in.estate.as_str(), sign_in.standing))
            .collect::<Vec<_>>(),
        [
            ("personal", SignInStanding::Absent),
            ("work", SignInStanding::Held)
        ]
    );
}

#[test]
fn an_installed_estate_whose_account_is_not_a_login_is_refused_naming_the_field() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    installing_estate(&machine, "personal", "not a login");

    let standings = SignInCheck::made_on(&machine).standings();

    let SignInStandings::Unchecked(EstateUnread { cause, .. }) = &standings else {
        panic!("an unreadable estate.json was checked as {standings}");
    };
    assert!(cause.contains("account"), "{cause}");
}

#[tokio::test]
async fn gh_is_installed_from_its_latest_release_read_anonymously() {
    let machine = FakeMachine::default();
    publishing_gh(&machine);

    installed(&machine).await.expect("gh installed");

    let gh = gh_within(machine.home_directory());
    assert_eq!(machine.gh_installs(), [gh]);
    assert_eq!(machine.anonymous_release_reads(), [gh_repository()]);
}

#[tokio::test]
async fn a_gh_already_installed_is_not_installed_again() {
    let machine = FakeMachine::default();
    machine.holds_gh();

    installed(&machine).await.expect("prerequisites");

    assert!(machine.gh_installs().is_empty());
    assert!(machine.anonymous_release_reads().is_empty());
}

#[tokio::test]
async fn a_gh_that_has_published_nothing_is_refused() {
    let machine = FakeMachine::default();

    let refusal = installed(&machine).await.expect_err("nothing published");

    let PrerequisiteUnmet::NothingPublished = refusal else {
        panic!("an unpublished gh was refused as {refusal}");
    };
}

#[tokio::test]
async fn a_gh_release_holding_nothing_for_this_platform_is_refused_with_what_it_does_hold() {
    let machine = FakeMachine::default();
    let release = ReleaseReading {
        version: Version::try_from("2.89.0").expect("a version"),
        assets: vec![ReleaseAsset {
            name: "gh_2.89.0_checksums.txt".to_owned(),
            download_url: Url::parse("https://example.invalid/checksums").expect("a url"),
        }],
    };
    machine.publish_release(gh_repository(), release.clone());

    let refusal = installed(&machine).await.expect_err("no matching asset");

    let PrerequisiteUnmet::NoAsset(unmatched) = refusal else {
        panic!("a release without gh's asset was refused as {refusal}");
    };
    assert_eq!(unmatched.release, release);
}

#[tokio::test]
async fn a_gh_whose_download_is_cut_off_is_refused_naming_where_it_was_going() {
    let machine = FakeMachine::default();
    publishing_gh(&machine);
    machine.make_downloading_fail("gh");

    let refusal = installed(&machine).await.expect_err("a cut-off download");

    let PrerequisiteUnmet::NotInstalled { gh, .. } = refusal else {
        panic!("a cut-off download was refused as {refusal}");
    };
    assert_eq!(gh, gh_within(machine.home_directory()));
}

#[test]
fn gh_sits_in_the_dotconfig_bin_directory() {
    let home = Path::new("/home/alice");

    assert_eq!(
        gh_within(home).parent(),
        Some(home.join(".dotconfig").join("bin").as_path())
    );
}

async fn signing_in(
    machine: &FakeMachine,
    asking: Asking,
) -> (PassSignIns, Vec<SignInAnnouncement>) {
    installing_estate(machine, "personal", "sample-account");
    let mut announced = Vec::new();
    let pass = SigningIn::asking(asking)
        .converged_in_pass(
            machine,
            &mut SignInCheck::made_on(machine),
            &mut BTreeSet::new(),
            &mut |announcement| announced.push(announcement),
        )
        .await;
    (pass, announced)
}

#[tokio::test]
async fn a_sign_in_as_the_account_converges_it_within_ten_minutes() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::As("sample-account".to_owned()));

    let (pass, _) = signing_in(&machine, Asking::Possible).await;

    assert_eq!(pass.signed_in, [account("sample-account")]);
    assert_eq!(machine.sign_in_attempts(), [SIGN_IN_DEADLINE]);
    assert_eq!(SIGN_IN_DEADLINE.as_secs(), 600);
}

#[tokio::test]
async fn a_sign_in_running_past_its_deadline_is_abandoned() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::OutOfTime);

    let (pass, _) = signing_in(&machine, Asking::Possible).await;

    assert!(matches!(
        pass.unsigned.as_slice(),
        [UnsignedIn {
            unmet: SignInUnmet::Refused(SignInRefused::OutOfTime { .. }),
            ..
        }]
    ));
}

#[tokio::test]
async fn a_sign_in_gh_ends_unsuccessfully_is_abandoned() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::Ended);

    let (pass, _) = signing_in(&machine, Asking::Possible).await;

    assert!(matches!(
        pass.unsigned.as_slice(),
        [UnsignedIn {
            unmet: SignInUnmet::Refused(SignInRefused::NotSignedIn),
            ..
        }]
    ));
}

#[tokio::test]
async fn a_sign_in_as_another_login_is_reported_left_in_gh_and_asked_again_with_its_own_deadline() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::As("another-login".to_owned()));
    machine.signs_in(ScriptedSignIn::As("sample-account".to_owned()));

    let (pass, announced) = signing_in(&machine, Asking::Possible).await;

    assert_eq!(pass.signed_in, [account("sample-account")]);
    assert_eq!(
        machine.sign_in_attempts(),
        [SIGN_IN_DEADLINE, SIGN_IN_DEADLINE]
    );
    let asking = Announcement::SignIn {
        wanted: AsAccount::from(account("sample-account")),
        within: SIGN_IN_DEADLINE,
    };
    let asking_again = Announcement::AskingAgain {
        misfit: AnotherAccount {
            signed_in: account("another-login"),
            wanted: account("sample-account"),
        },
        kept: account("another-login"),
    };
    assert_eq!(
        announced,
        [asking.clone(), asking_again, asking].map(SignInAnnouncement::ForAnAccount)
    );
    assert!(matches!(
        machine.assess_sign_in(&account("another-login")),
        Ok(Assessment::Held(_))
    ));
}

#[tokio::test]
async fn a_run_that_cannot_ask_refuses_a_sign_in_naming_the_account() {
    let machine = FakeMachine::default();

    let (pass, _) = signing_in(&machine, Asking::Impossible).await;

    let [
        UnsignedIn {
            sign_in,
            unmet: SignInUnmet::NoOneToAsk,
        },
    ] = pass.unsigned.as_slice()
    else {
        panic!("a run that cannot ask answered {pass:?}");
    };
    assert_eq!(sign_in.account, account("sample-account"));
    assert!(machine.sign_in_attempts().is_empty());
}

#[tokio::test]
async fn an_account_that_could_not_be_assessed_is_asked_for_no_sign_in() {
    let machine = FakeMachine::default();
    machine.cannot_assess_the_sign_in_of(&account("sample-account"));

    let (pass, announced) = signing_in(&machine, Asking::Possible).await;

    assert!(machine.sign_in_attempts().is_empty());
    assert!(
        pass.signed_in.is_empty() && pass.unsigned.is_empty(),
        "{pass:?}"
    );
    assert!(announced.is_empty(), "{announced:?}");
    assert_eq!(
        SignInCheck::made_on(&machine).standings(),
        SignInStandings::Checked {
            sign_ins: Vec::new(),
            unassessed: vec![UnassessedSignIn {
                estate: estate("personal"),
                account: account("sample-account"),
                cause: "gh could not be run for sample-account: gh could not reach GitHub"
                    .to_owned(),
            }],
        }
    );
}

#[test]
fn a_sign_in_that_cannot_be_assessed_is_set_aside_for_its_account_alone() {
    let machine = FakeMachine::default();
    machine.holds_gh();
    installing_estate(&machine, "personal", "Sample-Person");
    installing_estate(&machine, "work", "Sample-Worker");
    machine.holds_a_sign_in(&account("Sample-Person"), SignInStanding::Held);
    machine.cannot_assess_the_sign_in_of(&account("Sample-Worker"));

    let standings = SignInCheck::made_on(&machine).standings();

    let SignInStandings::Checked {
        sign_ins,
        unassessed,
    } = &standings
    else {
        panic!("readable estates went unchecked");
    };
    assert_eq!(
        sign_ins
            .iter()
            .map(|sign_in| (sign_in.account.clone(), sign_in.standing))
            .collect::<Vec<_>>(),
        vec![(account("Sample-Person"), SignInStanding::Held)]
    );
    assert_eq!(
        unassessed
            .iter()
            .map(|sign_in| (sign_in.estate.clone(), sign_in.account.clone()))
            .collect::<Vec<_>>(),
        vec![(estate("work"), account("Sample-Worker"))]
    );
    assert!(!standings.are_all_held());
}

fn a_converged_change_set() -> ChangeSet {
    ChangeSet {
        changes: Vec::new(),
        withdrawals: Vec::new(),
        undecided: Vec::new(),
        blocked: Vec::new(),
        uncloned: Vec::new(),
        unfetched: Vec::new(),
        converged: Vec::new(),
        found: Vec::new(),
        notices: Vec::new(),
        migrations: Vec::new(),
    }
}

#[test]
fn a_plan_finding_nothing_to_change_but_a_sign_in_due_is_not_converged() {
    let standings = standing_of_one_estate(SignInStanding::Expired);

    assert_eq!(
        standings.convergence_of_a_plan(&a_converged_change_set()),
        Convergence::Unconverged
    );
}

#[test]
fn a_plan_finding_nothing_to_change_and_every_sign_in_held_is_converged() {
    let standings = standing_of_one_estate(SignInStanding::Held);

    assert_eq!(
        standings.convergence_of_a_plan(&a_converged_change_set()),
        Convergence::Converged
    );
}
