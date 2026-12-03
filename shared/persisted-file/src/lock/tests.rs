use super::*;

#[test]
fn a_store_lock_is_the_file_beside_the_store_named_for_it() {
    assert_eq!(
        Lock::beside(Path::new("home/roster.json")).path(),
        Path::new("home/roster.json.lock")
    );
}

#[test]
fn an_unacquirable_lock_displays_its_file_and_cause() {
    let unacquirable = Unacquirable {
        path: PathBuf::from("roster.json.lock"),
        cause: io::Error::other("Access is denied."),
    };

    assert_eq!(
        unacquirable.to_string(),
        "roster.json.lock: Access is denied."
    );
}
