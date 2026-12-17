#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use std::path::{Path, PathBuf};

use dotfiles_configurator::{
    confirmation::Asking,
    convergence::ChangeSet,
    machine::{
        ReadMachine,
        release_reading::{ReleaseAsset, ReleaseReading},
    },
    prerequisite::{
        PrerequisiteUnmet, Prerequisites, SIGN_IN_DEADLINE, SignIn, SignInFailure, SignInStanding,
        SignInUnmet, assessed, gh_asset_for, gh_repository, gh_within, installed, signed_in,
    },
    version::Version,
};
use estates::Account;
use fake_machine::{FakeMachine, ScriptedSignIn};
use machine_manifest_document::EstateName;
use reqwest::Url;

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

fn with_gh(machine: &FakeMachine) -> PathBuf {
    let gh = gh_within(machine.home_directory());
    machine.holds_path(&gh);
    gh
}

fn publishing_gh(machine: &FakeMachine) -> String {
    let pattern = gh_asset_for(std::env::consts::OS, std::env::consts::ARCH)
        .expect("gh ships for the platform the tests run on");
    let dotfiles_configurator::configuration::AssetPattern::EndsWith(suffix) = pattern else {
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

fn standing_of_one_estate(standing: SignInStanding) -> Prerequisites {
    let machine = FakeMachine::default();
    let gh = with_gh(&machine);
    installing_estate(&machine, "personal", "Sample-Person");
    machine.holds_a_sign_in(&account("sample-person"), standing);

    let prerequisites = assessed(&machine).expect("assessed prerequisites");

    assert_eq!(
        prerequisites,
        Prerequisites::Ready {
            gh,
            sign_ins: vec![SignIn {
                estate: estate("personal"),
                account: account("Sample-Person"),
                standing,
            }],
            unassessed: Vec::new(),
        }
    );
    prerequisites
}

#[test]
fn an_estate_whose_account_gh_holds_working_is_signed_in() {
    let prerequisites = standing_of_one_estate(SignInStanding::Held);

    assert!(prerequisites.are_met());
}

#[test]
fn an_estate_whose_account_gh_holds_expired_needs_a_sign_in() {
    let prerequisites = standing_of_one_estate(SignInStanding::Expired);

    assert!(!prerequisites.are_met());
    assert!(prerequisites.to_string().contains("sign in Sample-Person"));
}

#[test]
fn an_estate_whose_account_gh_does_not_hold_needs_a_sign_in() {
    let prerequisites = standing_of_one_estate(SignInStanding::Absent);

    assert!(!prerequisites.are_met());
}

#[test]
fn a_machine_without_gh_assesses_no_sign_in_and_reports_installing_gh() {
    let machine = FakeMachine::default();
    installing_estate(&machine, "personal", "Sample-Person");

    let prerequisites = assessed(&machine).expect("assessed prerequisites");

    assert_eq!(
        prerequisites,
        Prerequisites::GhAbsent {
            gh: gh_within(machine.home_directory())
        }
    );
    assert!(!prerequisites.are_met());
    assert!(prerequisites.to_string().contains("install gh"));
    assert!(machine.gh_installs().is_empty());
}

#[test]
fn every_installed_estate_is_assessed_in_the_order_of_its_name() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    installing_estate(&machine, "work", "Sample-Employee");
    installing_estate(&machine, "personal", "Sample-Person");
    machine.holds_a_sign_in(&account("Sample-Employee"), SignInStanding::Held);

    let Prerequisites::Ready { sign_ins, .. } = assessed(&machine).expect("assessed") else {
        panic!("a machine holding gh was assessed as lacking it");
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
    with_gh(&machine);
    installing_estate(&machine, "personal", "not a login");

    let refusal = assessed(&machine).expect_err("an account that is not a login");

    let PrerequisiteUnmet::EstateUnread { cause, .. } = &refusal else {
        panic!("an unreadable estate.json was refused as {refusal}");
    };
    assert!(cause.contains("account"), "{cause}");
}

#[tokio::test]
async fn gh_is_installed_from_its_latest_release_read_anonymously_before_sign_ins_are_assessed() {
    let machine = FakeMachine::default();
    publishing_gh(&machine);
    installing_estate(&machine, "personal", "Sample-Person");

    let prerequisites = installed(&machine).await.expect("gh installed");

    let gh = gh_within(machine.home_directory());
    assert_eq!(machine.gh_installs(), std::slice::from_ref(&gh));
    assert_eq!(machine.anonymous_release_reads(), [gh_repository()]);
    let Prerequisites::Ready {
        gh: assessed_with,
        sign_ins,
        ..
    } = prerequisites
    else {
        panic!("gh was installed but assessed as absent");
    };
    assert_eq!(assessed_with, gh);
    assert_eq!(sign_ins.len(), 1);
}

#[tokio::test]
async fn a_gh_already_installed_is_not_installed_again() {
    let machine = FakeMachine::default();
    with_gh(&machine);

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

fn signing_in(
    machine: &FakeMachine,
    asking: Asking,
    as_account: &str,
) -> (
    Result<estates::Reached<estates::Read>, SignInUnmet>,
    Vec<String>,
) {
    let gh = with_gh(machine);
    let mut announced = Vec::new();
    let signed = signed_in(machine, &gh, asking, &account(as_account), &mut |line| {
        announced.push(line.to_owned());
    });
    (signed, announced)
}

#[test]
fn a_sign_in_as_the_account_converges_it_within_ten_minutes() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::As("sample-account".to_owned()));

    let (signed, _) = signing_in(&machine, Asking::Possible, "sample-account");

    assert!(signed.is_ok());
    assert_eq!(
        machine.sign_in_attempts(),
        vec![(account("sample-account"), SIGN_IN_DEADLINE)]
    );
    assert_eq!(SIGN_IN_DEADLINE.as_secs(), 600);
}

#[test]
fn a_sign_in_running_past_its_deadline_is_abandoned() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::OutOfTime);

    let (signed, _) = signing_in(&machine, Asking::Possible, "sample-account");

    assert!(matches!(
        signed,
        Err(SignInUnmet::Failed(SignInFailure::Abandoned { account: abandoned }))
            if abandoned == account("sample-account")
    ));
}

#[test]
fn a_sign_in_gh_ends_unsuccessfully_is_abandoned() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::Ended);

    let (signed, _) = signing_in(&machine, Asking::Possible, "sample-account");

    assert!(matches!(
        signed,
        Err(SignInUnmet::Failed(SignInFailure::Abandoned { .. }))
    ));
}

#[test]
fn a_sign_in_as_another_login_is_reported_left_in_gh_and_asked_again_with_its_own_deadline() {
    let machine = FakeMachine::default();
    machine.signs_in(ScriptedSignIn::As("another-login".to_owned()));
    machine.signs_in(ScriptedSignIn::As("sample-account".to_owned()));

    let (signed, announced) = signing_in(&machine, Asking::Possible, "sample-account");

    assert!(signed.is_ok());
    assert_eq!(
        machine.sign_in_attempts(),
        vec![
            (account("sample-account"), SIGN_IN_DEADLINE),
            (account("sample-account"), SIGN_IN_DEADLINE),
        ]
    );
    assert!(
        announced
            .iter()
            .any(|line| line.contains("another-login") && line.contains("sample-account")),
        "{announced:#?}"
    );
    let gh = gh_within(machine.home_directory());
    assert_eq!(
        machine
            .sign_in_standing(&gh, &account("another-login"))
            .unwrap(),
        SignInStanding::Held
    );
}

#[test]
fn a_run_that_cannot_ask_refuses_a_sign_in_naming_the_account() {
    let machine = FakeMachine::default();

    let (signed, _) = signing_in(&machine, Asking::Impossible, "sample-account");

    let Err(SignInUnmet::Failed(failure)) = signed else {
        panic!("a run that cannot ask signed in");
    };
    assert_eq!(
        failure,
        SignInFailure::NoOneToAsk {
            account: account("sample-account")
        }
    );
    assert!(failure.to_string().contains("sample-account"));
    assert!(machine.sign_in_attempts().is_empty());
}

#[test]
fn a_sign_in_that_cannot_be_assessed_is_set_aside_for_its_account_alone() {
    let machine = FakeMachine::default();
    with_gh(&machine);
    installing_estate(&machine, "personal", "Sample-Person");
    installing_estate(&machine, "work", "Sample-Worker");
    machine.holds_a_sign_in(&account("Sample-Person"), SignInStanding::Held);
    machine.cannot_assess_the_sign_in_of(&account("Sample-Worker"));

    let prerequisites = assessed(&machine).expect("one sign-in assessed is enough");

    let Prerequisites::Ready {
        sign_ins,
        unassessed,
        ..
    } = &prerequisites
    else {
        panic!("gh is installed");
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
    assert!(!prerequisites.are_met());
}

fn a_converged_change_set() -> ChangeSet {
    ChangeSet {
        changes: Vec::new(),
        withdrawals: Vec::new(),
        blocked: Vec::new(),
        uncloned: Vec::new(),
        converged: Vec::new(),
        found: Vec::new(),
        notices: Vec::new(),
        migrations: Vec::new(),
    }
}

#[test]
fn a_plan_finding_nothing_to_change_but_a_sign_in_due_is_not_converged() {
    let prerequisites = standing_of_one_estate(SignInStanding::Expired);

    assert!(!prerequisites.leave_a_plan_converged(&a_converged_change_set()));
}

#[test]
fn a_plan_finding_nothing_to_change_and_every_sign_in_held_is_converged() {
    let prerequisites = standing_of_one_estate(SignInStanding::Held);

    assert!(prerequisites.leave_a_plan_converged(&a_converged_change_set()));
}
