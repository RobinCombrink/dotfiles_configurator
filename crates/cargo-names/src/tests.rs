use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn a_name_cargo_admits_is_a_package_name(name in "[A-Za-z_][A-Za-z0-9_-]{0,20}") {
        prop_assert_eq!(PackageName::try_from(name.as_str()).map(String::from), Ok(name));
    }

    #[test]
    fn a_name_holding_a_character_outside_cargos_set_is_no_package_name(
        before in "[a-z]{1,8}",
        outside in "[ ./\\\\:@!+]",
        after in "[a-z]{0,8}",
    ) {
        let name = format!("{before}{outside}{after}");
        prop_assert_eq!(PackageName::try_from(name.as_str()), Err(NotAPackageName(name)));
    }

    #[test]
    fn a_name_holding_no_path_separator_is_a_binary_name(name in "[^/\\\\]{1,20}") {
        prop_assert!(BinaryName::try_from(name.as_str()).is_ok());
    }

    #[test]
    fn a_name_holding_a_path_separator_is_no_binary_name(
        before in "[a-z]{0,8}",
        separator in "[/\\\\]",
        after in "[a-z]{0,8}",
    ) {
        let name = format!("{before}{separator}{after}");
        prop_assert_eq!(BinaryName::try_from(name.as_str()), Err(NotABinaryName(name)));
    }

    #[test]
    fn a_package_names_its_main_binary_after_itself(name in "[A-Za-z_][A-Za-z0-9_-]{0,20}") {
        let package = PackageName::try_from(name.as_str()).expect("a package name");

        prop_assert_eq!(String::from(BinaryName::from(&package)), name);
    }
}

#[test]
fn a_package_name_starting_with_a_digit_is_refused() {
    let refusal = PackageName::try_from("7zip")
        .expect_err("a name Cargo refuses")
        .to_string();

    assert_eq!(
        refusal,
        "\"7zip\" is not a package name, which starts with a letter or `_` and holds only \
         letters, digits, `-` and `_`"
    );
}

#[test]
fn a_package_name_starting_with_a_hyphen_is_refused() {
    assert!(PackageName::try_from("-gate").is_err());
}

#[test]
fn an_empty_package_name_is_refused() {
    assert!(PackageName::try_from("").is_err());
}

#[test]
fn a_package_name_may_start_with_an_underscore() {
    assert!(PackageName::try_from("_gate").is_ok());
}

#[test]
fn a_package_name_may_hold_a_letter_outside_ascii() {
    assert!(PackageName::try_from("grüße").is_ok());
}

#[test]
fn an_empty_binary_name_is_refused() {
    assert!(BinaryName::try_from("").is_err());
}

#[test]
fn a_package_name_reads_back_from_its_bare_serialised_form() {
    let name: PackageName = serde_json::from_str("\"stop-gate\"").expect("it deserialises");

    assert_eq!(name.as_str(), "stop-gate");
}

#[test]
fn a_serialised_name_cargo_refuses_does_not_deserialise() {
    assert!(serde_json::from_str::<PackageName>("\"tools/gate\"").is_err());
}
