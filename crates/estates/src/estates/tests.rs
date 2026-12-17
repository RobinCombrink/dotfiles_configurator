use std::path::{Path, PathBuf};

use github_owner::Owner;
use machine_manifest_document::EstateName;
use platform::Platform;
use seeding::Seeding;

use super::*;
use crate::{
    Read, ReadAnswer, Write, WriteAnswer,
    seeders::{account, estate, owner, repositories_root, rooted},
};

struct Machine {
    estates: Estates,
    estate: EstateName,
    owner: Owner,
    account: Account,
}

fn one_estate_on(seeding: &mut Seeding, platform: Platform) -> Machine {
    let estate = estate(seeding);
    let owner = owner(seeding);
    let account = account(seeding);
    let estates = Estates::beneath_on(repositories_root(seeding), platform)
        .with(estate.clone(), [owner.clone()], account.clone())
        .expect("one estate");
    Machine {
        estates,
        estate,
        owner,
        account,
    }
}

fn one_estate(seeding: &mut Seeding) -> Machine {
    one_estate_on(seeding, Platform::Elsewhere)
}

fn directory(path: PathBuf) -> Directory {
    Directory::try_from(path).expect("an absolute directory")
}

fn root_of(machine: &Machine) -> PathBuf {
    machine
        .estates
        .root_of(&machine.estate)
        .expect("a held estate")
}

fn read_as(answer: ReadAnswer) -> Reached<Read> {
    let ReadAnswer::As(reached) = answer else {
        panic!("a read went anonymously where an account was due");
    };
    reached
}

fn write_as(answer: WriteAnswer) -> Reached<Write> {
    let WriteAnswer::As(reached) = answer else {
        panic!("a write was refused where an account was due");
    };
    reached
}

#[test]
fn an_owner_in_an_estate_is_read_as_its_estates_account_from_anywhere() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let reached = read_as(machine.estates.credential_for::<Read>(
        Subject::Owner(machine.owner.clone()),
        &directory(rooted(&mut seeding)),
    ));

    assert_eq!(reached.account(), &machine.account);
    assert_eq!(reached.reach(), &Reach::OwnersEstate(machine.estate));
}

#[test]
fn an_owner_in_an_estate_is_written_as_its_estates_account_from_anywhere() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let reached = write_as(machine.estates.credential_for::<Write>(
        Subject::Owner(machine.owner.clone()),
        &directory(rooted(&mut seeding)),
    ));

    assert_eq!(reached.account(), &machine.account);
    assert_eq!(reached.reach(), &Reach::OwnersEstate(machine.estate));
}

#[test]
fn an_owner_in_an_estate_asked_from_another_estates_root_is_reached_as_its_own_estates_account() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);
    let other = EstateName::try_from(format!("{}-other", machine.estate)).expect("an estate");
    let estates = machine
        .estates
        .clone()
        .with(other.clone(), [owner(&mut seeding)], account(&mut seeding))
        .expect("two estates");
    let other_root = estates.root_of(&other).expect("a held estate");

    let reached = write_as(
        estates.credential_for::<Write>(Subject::Owner(machine.owner), &directory(other_root)),
    );

    assert_eq!(reached.account(), &machine.account);
    assert_eq!(reached.reach(), &Reach::OwnersEstate(machine.estate));
}

#[test]
fn an_owner_in_no_estate_asked_from_an_estate_root_is_read_as_that_estates_account() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let reached = read_as(machine.estates.credential_for::<Read>(
        Subject::Owner(owner(&mut seeding)),
        &directory(root_of(&machine)),
    ));

    assert_eq!(reached.account(), &machine.account);
    assert_eq!(reached.reach(), &Reach::DirectorysEstate(machine.estate));
}

#[test]
fn an_owner_in_no_estate_asked_from_beneath_an_estate_root_is_written_as_that_estates_account() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);
    let beneath = root_of(&machine).join("clone").join("src");

    let reached = write_as(
        machine
            .estates
            .credential_for::<Write>(Subject::Owner(owner(&mut seeding)), &directory(beneath)),
    );

    assert_eq!(reached.account(), &machine.account);
    assert_eq!(reached.reach(), &Reach::DirectorysEstate(machine.estate));
}

#[test]
fn an_unowned_subject_asked_from_beneath_an_estate_root_is_written_as_that_estates_account() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let reached = write_as(
        machine
            .estates
            .credential_for::<Write>(Subject::Unowned, &directory(root_of(&machine).join("gist"))),
    );

    assert_eq!(reached.account(), &machine.account);
    assert_eq!(reached.reach(), &Reach::DirectorysEstate(machine.estate));
}

#[test]
fn an_owner_in_no_estate_read_from_outside_every_estate_root_goes_anonymously() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let answer = machine.estates.credential_for::<Read>(
        Subject::Owner(owner(&mut seeding)),
        &directory(rooted(&mut seeding)),
    );

    assert_eq!(answer, ReadAnswer::Anonymous);
}

#[test]
fn an_owner_in_no_estate_written_from_outside_every_estate_root_is_refused_naming_the_owner() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);
    let stranger = owner(&mut seeding);

    let answer = machine.estates.credential_for::<Write>(
        Subject::Owner(stranger.clone()),
        &directory(rooted(&mut seeding)),
    );

    assert_eq!(answer, WriteAnswer::Refused(Subject::Owner(stranger)));
}

#[test]
fn an_unowned_subject_read_from_outside_every_estate_root_goes_anonymously() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let answer = machine
        .estates
        .credential_for::<Read>(Subject::Unowned, &directory(rooted(&mut seeding)));

    assert_eq!(answer, ReadAnswer::Anonymous);
}

#[test]
fn an_unowned_subject_written_from_outside_every_estate_root_is_refused_as_unowned() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let answer = machine
        .estates
        .credential_for::<Write>(Subject::Unowned, &directory(rooted(&mut seeding)));

    assert_eq!(answer, WriteAnswer::Refused(Subject::Unowned));
}

#[test]
fn a_directory_whose_name_only_begins_with_an_estates_name_is_outside_its_root() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);
    let sibling = machine
        .estates
        .repositories_root()
        .as_path()
        .join(format!("{}shop", machine.estate));

    let answer = machine
        .estates
        .credential_for::<Read>(Subject::Unowned, &directory(sibling));

    assert_eq!(answer, ReadAnswer::Anonymous);
}

fn case_flipped(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_ascii_uppercase())
}

#[test]
fn on_windows_a_directory_spelled_in_another_case_is_beneath_the_estate_root() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate_on(&mut seeding, Platform::Windows);

    let reached = read_as(machine.estates.credential_for::<Read>(
        Subject::Unowned,
        &directory(case_flipped(&root_of(&machine))),
    ));

    assert_eq!(reached.reach(), &Reach::DirectorysEstate(machine.estate));
}

#[test]
fn elsewhere_a_directory_spelled_in_another_case_is_outside_the_estate_root() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate_on(&mut seeding, Platform::Elsewhere);

    let answer = machine.estates.credential_for::<Read>(
        Subject::Unowned,
        &directory(case_flipped(&root_of(&machine))),
    );

    assert_eq!(answer, ReadAnswer::Anonymous);
}

#[test]
fn an_estate_root_is_the_repositories_root_joined_with_the_estates_name() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    assert_eq!(
        root_of(&machine),
        machine
            .estates
            .repositories_root()
            .as_path()
            .join(machine.estate.as_str())
    );
}

#[test]
fn an_estate_the_machine_does_not_carry_has_no_root() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    assert_eq!(machine.estates.root_of(&estate(&mut seeding)), None);
}

#[test]
fn an_estate_named_twice_is_refused() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);

    let refusal = machine
        .estates
        .with(
            machine.estate.clone(),
            [owner(&mut seeding)],
            account(&mut seeding),
        )
        .expect_err("an estate named twice");

    assert_eq!(refusal, EstatesRefused::EstateListedTwice(machine.estate));
}

#[test]
fn an_owner_in_two_estates_is_refused_naming_both() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate(&mut seeding);
    let second = EstateName::try_from(format!("{}-second", machine.estate)).expect("an estate");

    let refusal = machine
        .estates
        .with(
            second.clone(),
            [machine.owner.clone()],
            account(&mut seeding),
        )
        .expect_err("an owner in two estates");

    assert_eq!(
        refusal,
        EstatesRefused::OwnerInTwoEstates {
            owner: machine.owner,
            first: machine.estate,
            second,
        }
    );
}

#[test]
fn an_owner_listed_twice_in_one_estate_is_refused() {
    let mut seeding = seeding::seeding!();
    let twice = owner(&mut seeding);
    let named = estate(&mut seeding);

    let refusal = Estates::beneath_on(repositories_root(&mut seeding), Platform::Elsewhere)
        .with(
            named.clone(),
            [twice.clone(), twice.clone()],
            account(&mut seeding),
        )
        .expect_err("an owner listed twice");

    assert_eq!(
        refusal,
        EstatesRefused::OwnerListedTwice {
            owner: twice,
            estate: named,
        }
    );
}

#[test]
fn on_windows_two_estates_whose_names_differ_only_in_case_share_a_root_and_are_refused() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate_on(&mut seeding, Platform::Windows);
    let shouted =
        EstateName::try_from(machine.estate.as_str().to_ascii_uppercase()).expect("an estate");

    let refusal = machine
        .estates
        .with(
            shouted.clone(),
            [owner(&mut seeding)],
            account(&mut seeding),
        )
        .expect_err("two estates on one root");

    let EstatesRefused::RootsOverlap { first, second, .. } = refusal else {
        panic!("two estates on one root were refused as {refusal}");
    };
    assert_eq!((first, second), (machine.estate, shouted));
}

#[test]
fn elsewhere_two_estates_whose_names_differ_only_in_case_have_roots_of_their_own() {
    let mut seeding = seeding::seeding!();
    let machine = one_estate_on(&mut seeding, Platform::Elsewhere);
    let shouted =
        EstateName::try_from(machine.estate.as_str().to_ascii_uppercase()).expect("an estate");

    let estates = machine.estates.with(
        shouted.clone(),
        [owner(&mut seeding)],
        account(&mut seeding),
    );

    assert!(estates.is_ok());
}

fn manifest_naming(home: &Path, root: &Path, estates: &[&EstateName]) {
    let manifest = serde_json::json!({
        "version": 2,
        "labels": { "class": "personal", "host": "workstation" },
        "configuration_sources": [],
        "repositories_root": root,
        "estates": estates.iter().map(|estate| estate.as_str()).collect::<Vec<_>>(),
        "slots_per_bank": 2,
    });
    written(&MachineManifest::path_within(home), &manifest.to_string());
}

fn written(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().expect("a file in a directory")).expect("a directory");
    std::fs::write(path, contents).expect("a written file");
}

fn estate_file_for(home: &Path, estate: &EstateName, contents: &str) {
    written(&estate_file_within(home, estate), contents);
}

fn estate_json(owner: &Owner, account: &Account) -> String {
    serde_json::json!({
        "owners": { owner.as_declared(): { "tracker": "github" } },
        "account": account.as_declared(),
        "markdown_width": 100,
    })
    .to_string()
}

#[test]
fn a_loaded_machine_holds_each_listed_estates_owners_and_account() {
    let mut seeding = seeding::seeding!();
    let home = tempfile::tempdir().expect("a home");
    let root = rooted(&mut seeding);
    let named = estate(&mut seeding);
    let listed = owner(&mut seeding);
    let reaching = account(&mut seeding);
    manifest_naming(home.path(), &root, &[&named]);
    estate_file_for(home.path(), &named, &estate_json(&listed, &reaching));

    let estates = Estates::load_on(home.path(), Platform::Elsewhere).expect("a loaded machine");

    let reached = read_as(
        estates.credential_for::<Read>(Subject::Owner(listed), &directory(rooted(&mut seeding))),
    );
    assert_eq!(reached.account(), &reaching);
    assert_eq!(estates.root_of(&named), Some(root.join(named.as_str())));
}

#[test]
fn a_version_1_manifest_loads_its_estates_from_their_estate_files() {
    let mut seeding = seeding::seeding!();
    let home = tempfile::tempdir().expect("a home");
    let root = rooted(&mut seeding);
    let named = estate(&mut seeding);
    let listed = owner(&mut seeding);
    let reaching = account(&mut seeding);
    let manifest = serde_json::json!({
        "machine": {
            "repositories_directory_path": root.join("Personal"),
            "estates": {
                named.as_str(): { "owners": [], "account": "someone-else" }
            },
            "class": "personal",
            "configuration_sources": [],
        }
    });
    written(
        &MachineManifest::path_within(home.path()),
        &manifest.to_string(),
    );
    estate_file_for(home.path(), &named, &estate_json(&listed, &reaching));

    let estates = Estates::load_on(home.path(), Platform::Elsewhere).expect("a loaded machine");

    assert_eq!(
        estates.accounts().collect::<Vec<_>>(),
        [(&named, &reaching)]
    );
    assert_eq!(estates.root_of(&named), Some(root.join(named.as_str())));
}

fn refused_load(home: &Path) -> Unloaded {
    Estates::load_on(home, Platform::Elsewhere).expect_err("a refused load")
}

fn one_listed_estate(seeding: &mut Seeding, home: &Path) -> EstateName {
    let named = estate(seeding);
    manifest_naming(home, &rooted(seeding), &[&named]);
    named
}

#[test]
fn a_machine_without_a_manifest_does_not_load() {
    let home = tempfile::tempdir().expect("a home");

    let refusal = refused_load(home.path());

    let Unloaded::Manifest(persisted_file::Unread::Absent { .. }) = refusal else {
        panic!("a missing manifest was refused as {refusal}");
    };
}

#[test]
fn a_listed_estate_without_an_estate_file_refuses_the_load_naming_the_file() {
    let mut seeding = seeding::seeding!();
    let home = tempfile::tempdir().expect("a home");
    let named = one_listed_estate(&mut seeding, home.path());

    let refusal = refused_load(home.path());

    let Unloaded::EstateFile {
        estate,
        unread: persisted_file::Unread::Absent { path },
    } = refusal
    else {
        panic!("a missing estate.json was refused as {refusal}");
    };
    assert_eq!(estate, named);
    assert_eq!(path, estate_file_within(home.path(), &named));
}

fn malformed_field(seeding: &mut Seeding, contents: &str) -> String {
    let home = tempfile::tempdir().expect("a home");
    let named = one_listed_estate(seeding, home.path());
    estate_file_for(home.path(), &named, contents);

    let refusal = refused_load(home.path());

    let Unloaded::EstateFile {
        unread: persisted_file::Unread::Malformed { path, misfit },
        ..
    } = refusal
    else {
        panic!("a malformed estate.json was refused as {refusal}");
    };
    assert_eq!(path, estate_file_within(home.path(), &named));
    misfit.field
}

#[test]
fn a_listed_estate_whose_estate_file_is_not_json_refuses_the_load() {
    let mut seeding = seeding::seeding!();

    let field = malformed_field(&mut seeding, "{ owners");

    assert!(!field.is_empty());
}

#[test]
fn a_listed_estate_whose_estate_file_lacks_an_owners_object_refuses_the_load() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);

    let field = malformed_field(
        &mut seeding,
        &serde_json::json!({ "owners": [], "account": reaching.as_declared() }).to_string(),
    );

    assert_eq!(field, "owners");
}

#[test]
fn a_listed_estate_whose_account_is_not_a_github_login_refuses_the_load() {
    let mut seeding = seeding::seeding!();
    let listed = owner(&mut seeding);

    let field = malformed_field(
        &mut seeding,
        &serde_json::json!({ "owners": { listed.as_declared(): {} }, "account": "not a login" })
            .to_string(),
    );

    assert_eq!(field, "account");
}

#[test]
fn a_listed_estate_naming_no_account_refuses_the_load() {
    let mut seeding = seeding::seeding!();
    let listed = owner(&mut seeding);

    let field = malformed_field(
        &mut seeding,
        &serde_json::json!({ "owners": { listed.as_declared(): {} } }).to_string(),
    );

    assert_eq!(field, ".");
}

#[test]
fn the_estates_directory_is_the_estates_folder_of_the_manifest_directory() {
    let home = PathBuf::from("home");

    assert_eq!(
        estates_directory_within(&home),
        home.join(".dotconfig").join("estates")
    );
}

#[test]
fn an_estates_file_is_its_estate_json_in_its_folder_of_the_estates_directory() {
    let home = PathBuf::from("home");
    let estate = EstateName::try_from("work").expect("an estate name");

    assert_eq!(
        estate_file_within(&home, &estate),
        estates_directory_within(&home)
            .join("work")
            .join("estate.json")
    );
}
