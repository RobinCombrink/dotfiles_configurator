use {super::*, crate::CrateVersion};

fn read(stated: &str) -> Result<PackageCurrency<CrateVersion>, serde_json::Error> {
    serde_json::from_str(stated)
}

#[test]
fn a_stated_version_is_the_one_version_the_package_is_kept_at() {
    assert_eq!(
        read(r#""1.2.3""#).unwrap(),
        PackageCurrency::Exactly(CrateVersion::try_from("1.2.3").unwrap())
    );
}

#[test]
fn a_version_stated_as_nothing_is_the_latest() {
    assert_eq!(read("null").unwrap(), PackageCurrency::Latest);
}

#[test]
fn a_version_the_manager_cannot_read_is_refused_rather_than_read_as_the_latest() {
    assert!(read(r#""^1""#).is_err());
}

#[test]
fn the_latest_is_written_back_as_no_version_at_all() {
    assert_eq!(
        serde_json::to_string(&PackageCurrency::<CrateVersion>::Latest).unwrap(),
        "null"
    );
}
