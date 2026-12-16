use super::*;

fn estate(named: &str) -> EstateName {
    EstateName::try_from(named).expect("an estate name")
}

#[test]
fn estate_names_differing_only_in_case_are_different_estates() {
    assert_ne!(estate("Work"), estate("work"));
}

#[test]
fn an_estate_name_holding_a_separator_is_refused() {
    assert!(EstateName::try_from("work/sample-employer").is_err());
    assert!(EstateName::try_from("work\\sample-employer").is_err());
}

#[test]
fn an_empty_estate_name_is_refused() {
    assert_eq!(EstateName::try_from(""), Err(NotAnEstateName::Unnamed));
}

#[test]
fn an_estate_named_for_a_windows_device_is_refused_in_any_case() {
    assert_eq!(
        EstateName::try_from("Com1"),
        Err(NotAnEstateName::DeviceName("Com1".to_owned()))
    );
}
