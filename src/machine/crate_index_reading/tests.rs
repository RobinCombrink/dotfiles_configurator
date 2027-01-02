use {super::*, proptest::prelude::*};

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

#[derive(Debug, Clone)]
struct Published {
    release: (u64, u64, u64),
    pre_release: Option<String>,
    yanked: bool,
}

impl Published {
    fn spelled(&self) -> String {
        let (major, minor, patch) = self.release;
        match &self.pre_release {
            Some(pre_release) => format!("{major}.{minor}.{patch}-{pre_release}"),
            None => format!("{major}.{minor}.{patch}"),
        }
    }
}

fn published() -> impl Strategy<Value = Published> {
    (
        (0_u64..30, 0_u64..30, 0_u64..30),
        proptest::option::of("(alpha|beta|rc)\\.[0-9]"),
        any::<bool>(),
    )
        .prop_map(|(release, pre_release, yanked)| Published {
            release,
            pre_release,
            yanked,
        })
}

proptest! {
    #[test]
    fn the_newest_release_is_the_highest_listed_that_is_neither_yanked_nor_a_pre_release(
        versions in proptest::collection::vec(published(), 0..6),
    ) {
        let spelled: Vec<(String, bool)> = versions
            .iter()
            .map(|version| (version.spelled(), version.yanked))
            .collect();
        let lines: Vec<(&str, bool)> = spelled
            .iter()
            .map(|(version, yanked)| (version.as_str(), *yanked))
            .collect();
        let highest = versions
            .iter()
            .filter(|version| !version.yanked && version.pre_release.is_none())
            .max_by_key(|version| version.release);

        match (newest_listed(&ripgrep(), &listed(&lines)), highest) {
            (Ok(newest), Some(highest)) => prop_assert_eq!(
                newest,
                CrateVersion::try_from(highest.spelled().as_str()).unwrap()
            ),
            (Err(CrateIndexReadFailure::NoRelease { crate_name }), None) => {
                prop_assert_eq!(crate_name, ripgrep());
            }
            (answered, highest) => prop_assert!(false, "{:?} for {:?}", answered, highest),
        }
    }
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
