use super::*;
use crate::seeders::{account, owner};

#[test]
fn an_estate_file_reads_the_owners_its_owners_object_keys_and_its_account() {
    let mut seeding = seeding::seeding!();
    let first = owner(&mut seeding);
    let second = owner(&mut seeding);
    let reaching = account(&mut seeding);
    let text = serde_json::json!({
        "owners": { first.as_declared(): { "tracker": "github" }, second.as_declared(): {} },
        "account": reaching.as_declared(),
    })
    .to_string();

    let (mut owners, account) = EstateFile::decoded(&text)
        .expect("an estate.json")
        .into_parts();

    owners.sort();
    let mut expected = vec![first, second];
    expected.sort();
    assert_eq!((owners, account), (expected, reaching));
}

#[test]
fn an_estate_file_passes_over_every_member_it_does_not_read() {
    let mut seeding = seeding::seeding!();
    let listed = owner(&mut seeding);
    let reaching = account(&mut seeding);
    let text = serde_json::json!({
        "owners": { listed.as_declared(): { "anything": [1, 2] } },
        "account": reaching.as_declared(),
        "push": { "proof": "tip" },
        "markdown_width": 100,
    })
    .to_string();

    let file = EstateFile::decoded(&text).expect("an estate.json");

    assert_eq!(file.into_parts(), (vec![listed], reaching));
}

#[test]
fn an_estate_file_keying_an_owner_github_would_not_name_is_refused_naming_owners() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let text = serde_json::json!({
        "owners": { "not an owner": {} },
        "account": reaching.as_declared(),
    })
    .to_string();

    let misfit = EstateFile::decoded(&text).expect_err("an owner GitHub would not name");

    assert!(misfit.field.starts_with("owners"), "{misfit:?}");
}
