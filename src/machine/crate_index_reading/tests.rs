use {super::*, proptest::prelude::*};

// 2027-01-02: `https://index.crates.io/se/mv/semver`.
const SEMVER: &str = include_str!("tests/recordings/semver.jsonl");

#[test]
fn the_newest_release_is_read_out_of_what_crates_io_lists_for_a_crate() {
    let semver = PackageName::try_from("semver").expect("a package name");

    assert_eq!(newest_listed(&semver, SEMVER).unwrap(), version("1.0.28"));
}

fn ripgrep() -> PackageName {
    PackageName::try_from("ripgrep").expect("a package name")
}

#[test]
fn a_crate_answered_with_404_is_one_crates_io_does_not_hold() {
    let refusal = listing_answered_with(&ripgrep(), StatusCode::NOT_FOUND).unwrap_err();

    let CrateIndexReadFailure::NoCrateNamed { crate_name } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(crate_name, ripgrep());
}

proptest! {
    #[test]
    fn a_listing_is_there_to_read_exactly_when_crates_io_answers_with_success(
        code in (100_u16..1000).prop_filter("404 has a rule of its own", |code| *code != 404),
    ) {
        let answered = StatusCode::from_u16(code).unwrap();

        match listing_answered_with(&ripgrep(), answered) {
            Ok(()) => prop_assert!((200..300).contains(&code)),
            Err(CrateIndexReadFailure::Refused { status, .. }) => {
                prop_assert!(!(200..300).contains(&code));
                prop_assert_eq!(status, answered);
            }
            Err(other) => prop_assert!(false, "{:?}", other),
        }
    }
}

fn listed(lines: &[(&str, bool)]) -> String {
    lines
        .iter()
        .map(|(version, yanked)| {
            format!(
                "{{\"name\":\"ripgrep\",\"vers\":\"{version}\",\"deps\":[],\"cksum\":\"00\",\
                 \"features\":{{}},\"yanked\":{yanked}}}\n"
            )
        })
        .collect()
}

fn version(spelled: &str) -> CrateVersion {
    CrateVersion::try_from(spelled).unwrap()
}

#[test]
fn the_newest_release_is_the_highest_version_rather_than_the_last_one_listed() {
    let index = listed(&[("14.1.1", false), ("15.1.0", false), ("14.1.2", false)]);

    assert_eq!(
        newest_listed(&ripgrep(), &index).unwrap(),
        version("15.1.0")
    );
}

#[test]
fn a_yanked_version_is_never_the_newest_release() {
    let index = listed(&[("14.1.1", false), ("15.1.0", true)]);

    assert_eq!(
        newest_listed(&ripgrep(), &index).unwrap(),
        version("14.1.1")
    );
}

#[test]
fn a_pre_release_is_never_the_newest_release() {
    let index = listed(&[("14.1.1", false), ("15.0.0-beta.1", false)]);

    assert_eq!(
        newest_listed(&ripgrep(), &index).unwrap(),
        version("14.1.1")
    );
}

#[test]
fn a_crate_with_nothing_but_yanked_versions_has_no_newest_release() {
    let refusal = newest_listed(&ripgrep(), &listed(&[("14.1.1", true)])).unwrap_err();

    let CrateIndexReadFailure::NoRelease { crate_name } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(crate_name, ripgrep());
}

#[test]
fn a_line_that_is_not_an_index_entry_is_refused_rather_than_skipped() {
    let index = format!("{}not json\n", listed(&[("14.1.1", false)]));

    let refusal = newest_listed(&ripgrep(), &index).unwrap_err();

    let CrateIndexReadFailure::EntryUnparsed { .. } = refusal else {
        panic!("{refusal:?}");
    };
}

#[test]
fn a_listed_version_that_is_not_one_is_refused_holding_what_was_listed() {
    let refusal = newest_listed(&ripgrep(), &listed(&[("fourteen", false)])).unwrap_err();

    let CrateIndexReadFailure::ListsAnUnreadableVersion { listed, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(listed, "fourteen");
}
