use serde_json::error::Category;

use super::*;

fn decoded(estates: &str) -> Result<Estates, serde_json::Error> {
    serde_json::from_str(estates)
}

fn refusal_of(estates: &str) -> serde_json::Error {
    decoded(estates).expect_err("estates that do not fit")
}

#[test]
fn estates_are_known_by_the_names_they_are_written_under() {
    let estates = decoded(
        r#"{
            "work": { "owners": ["sample-login", "sample-employer"], "account": "sample-login" },
            "personal": { "owners": ["RobinCombrink"], "account": "RobinCombrink" }
        }"#,
    )
    .expect("declared estates");

    assert_eq!(
        estates.names().map(EstateName::as_str).collect::<Vec<_>>(),
        ["personal", "work"]
    );
}

#[test]
fn an_estate_naming_no_account_is_refused_as_data_that_does_not_fit() {
    assert_eq!(
        refusal_of(r#"{ "work": { "owners": ["sample-employer"] } }"#).classify(),
        Category::Data
    );
}

#[test]
fn an_estate_listing_no_owners_field_is_refused_as_data_that_does_not_fit() {
    assert_eq!(
        refusal_of(r#"{ "work": { "account": "sample-employer" } }"#).classify(),
        Category::Data
    );
}

#[test]
fn an_estate_written_as_a_bare_list_of_owners_is_refused_as_data_that_does_not_fit() {
    assert_eq!(
        refusal_of(r#"{ "personal": ["RobinCombrink"] }"#).classify(),
        Category::Data
    );
}

#[test]
fn an_estate_naming_its_account_twice_is_refused_as_data_that_does_not_fit() {
    assert_eq!(
        refusal_of(
            r#"{ "work": { "owners": [], "account": "sample-employer", "account": "Robin-Combrink" } }"#
        )
        .classify(),
        Category::Data
    );
}

#[test]
fn an_account_github_would_not_name_is_refused() {
    let refusal =
        refusal_of(r#"{ "work": { "owners": ["sample-employer"], "account": "Robin Combrink" } }"#);

    assert!(refusal.to_string().contains("Robin Combrink"), "{refusal}");
}

#[test]
fn an_owner_listed_twice_in_one_estate_is_refused() {
    let refusal = refusal_of(
        r#"{ "work": { "owners": ["sample-employer", "Sample-Employer"], "account": "sample-login" } }"#,
    );

    assert!(refusal.to_string().contains("listed twice"), "{refusal}");
}

#[test]
fn an_estate_listed_twice_is_refused_rather_than_the_last_one_winning() {
    let refusal = refusal_of(
        r#"{ "work": { "owners": ["sample-employer"], "account": "sample-employer" },
             "work": { "owners": ["Robin-Combrink"], "account": "Robin-Combrink" } }"#,
    );

    assert!(refusal.to_string().contains("listed twice"), "{refusal}");
}

#[test]
fn an_owner_in_two_estates_is_refused_naming_the_owner_and_both_estates() {
    let refusal = refusal_of(
        r#"{ "personal": { "owners": ["RobinCombrink"], "account": "RobinCombrink" },
             "work": { "owners": ["robincombrink"], "account": "Robin-Combrink" } }"#,
    )
    .to_string();

    for named in ["robincombrink", "personal", "work"] {
        assert!(refusal.contains(named), "{named}: {refusal}");
    }
}

#[test]
fn an_estate_whose_name_cannot_be_a_directory_is_refused() {
    let refusal = refusal_of(
        r#"{ "../work": { "owners": ["sample-employer"], "account": "sample-employer" } }"#,
    );

    assert!(refusal.to_string().contains("../work"), "{refusal}");
}

#[test]
fn an_estate_listing_something_that_is_not_an_owner_is_refused() {
    let refusal = refusal_of(
        r#"{ "work": { "owners": ["sample employer"], "account": "sample-employer" } }"#,
    );

    assert!(refusal.to_string().contains("sample employer"), "{refusal}");
}

#[test]
fn estates_written_as_a_list_are_refused() {
    assert_eq!(
        refusal_of(r#"["personal", "work"]"#).classify(),
        Category::Data
    );
}
