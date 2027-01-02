use {super::*, proptest::prelude::*, regex::Regex, std::hash::DefaultHasher};

fn version(stated: &str) -> DotnetToolVersion {
    DotnetToolVersion::try_from(stated).unwrap()
}

fn hash_of(version: &DotnetToolVersion) -> u64 {
    let mut hasher = DefaultHasher::new();
    version.hash(&mut hasher);
    hasher.finish()
}

fn written(parts: &[u32]) -> String {
    parts
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn padded(parts: &[u32]) -> [u32; 4] {
    std::array::from_fn(|position| parts.get(position).copied().unwrap_or(0))
}

fn some_parts() -> impl Strategy<Value = Vec<u32>> {
    prop::collection::vec(prop_oneof![0..3_u32, 8..12_u32, any::<u32>()], 1..=4)
}

const A_PRE_RELEASE: &str = "[a-zA-Z][0-9a-zA-Z-]{0,4}(\\.[1-9][0-9]{0,2}){0,2}";

const RESEMBLING_A_VERSION: &str =
    r"[0-9]{1,2}(\.[0-9]{0,2}){0,5}(-[01ab. -]{0,5})?(\+[01ab. +-]{0,5})?";

proptest! {
    #[test]
    fn nuget_versions_order_as_their_four_parts_do_with_each_missing_part_a_zero(
        one in some_parts(),
        other in some_parts(),
    ) {
        prop_assert_eq!(
            version(&written(&one)).cmp(&version(&written(&other))),
            padded(&one).cmp(&padded(&other))
        );
    }

    #[test]
    fn a_nuget_release_is_newer_than_each_of_its_pre_releases(
        parts in some_parts(),
        label in A_PRE_RELEASE,
    ) {
        let release = version(&written(&parts));
        let pre_release = version(&format!("{release}-{label}"));

        prop_assert!(pre_release < release, "{:?} {:?}", pre_release, release);
    }

    #[test]
    fn a_nuget_version_written_with_trailing_zero_parts_is_the_same_version(
        parts in some_parts(),
        label in prop::option::of(A_PRE_RELEASE),
    ) {
        let suffix = label.map(|label| format!("-{label}")).unwrap_or_default();
        let short = version(&format!("{}{suffix}", written(&parts)));
        let long = version(&format!("{}{suffix}", written(&padded(&parts))));

        prop_assert_eq!(&short, &long);
        prop_assert_eq!(hash_of(&short), hash_of(&long));
    }

    #[test]
    fn a_nuget_version_is_the_same_whatever_the_case_of_its_label_and_whatever_its_metadata(
        parts in some_parts(),
        label in A_PRE_RELEASE,
        metadata in "[0-9a-zA-Z-]{1,6}",
    ) {
        let stated = format!("{}-{label}", written(&parts));
        let restated = format!("{}+{metadata}", stated.to_ascii_uppercase());

        prop_assert_eq!(version(&stated), version(&restated));
    }

    #[test]
    fn a_nuget_version_displays_as_it_was_written(stated in RESEMBLING_A_VERSION) {
        if let Ok(read) = DotnetToolVersion::try_from(stated.as_str()) {
            prop_assert_eq!(read.to_string(), stated);
        }
    }

    #[test]
    fn the_dotnet_tool_version_pattern_admits_exactly_the_versions_a_dotnet_tool_version_admits(
        stated in RESEMBLING_A_VERSION,
    ) {
        let pattern = Regex::new(NUGET_VERSION_PATTERN).unwrap();

        prop_assert_eq!(
            pattern.is_match(&stated),
            DotnetToolVersion::try_from(stated.as_str()).is_ok(),
            "{}",
            stated
        );
    }
}

// 2027-01-02: the order NuGet documents, newest first, at
// https://learn.microsoft.com/en-us/nuget/concepts/package-versioning.
#[test]
fn pre_releases_order_as_nuget_documents() {
    let newest_first = [
        "1.0.1",
        "1.0.1-zzz",
        "1.0.1-rc.10",
        "1.0.1-rc.2",
        "1.0.1-open",
        "1.0.1-beta",
        "1.0.1-alpha2",
        "1.0.1-alpha10",
        "1.0.1-aaa",
    ]
    .map(version);

    assert!(
        newest_first.is_sorted_by(|newer, older| newer > older),
        "{newest_first:?}"
    );
}

#[test]
fn a_pre_release_label_orders_numbers_below_text_and_a_shorter_label_below_a_longer_one() {
    let oldest_first = ["1.0.0-2", "1.0.0-10", "1.0.0-alpha", "1.0.0-alpha.1"].map(version);

    assert!(
        oldest_first.is_sorted_by(|older, newer| older < newer),
        "{oldest_first:?}"
    );
}

#[test]
fn versions_nuget_documents_as_the_same_are_equal() {
    for (one, other) in [
        ("1.00", "1.0"),
        ("1.01.1", "1.1.1"),
        ("1.00.0.1", "1.0.0.1"),
        ("1.0.0.0", "1.0.0"),
        ("1.0.01.0", "1.0.1"),
        ("1.0.7+r3456", "1.0.7"),
        ("1", "1.0.0.0"),
        ("1.0.0-alpha", "1.0.0-Alpha"),
    ] {
        assert_eq!(version(one), version(other));
    }
}

#[test]
fn what_nuget_reads_no_version_in_is_refused() {
    for (stated, reason) in [
        ("", NugetVersionFault::PartNotANumber),
        ("1..2", NugetVersionFault::PartNotANumber),
        ("v1.2.3", NugetVersionFault::PartNotANumber),
        ("[1.2.3]", NugetVersionFault::PartNotANumber),
        ("1.2.3.4.5", NugetVersionFault::MoreThanFourParts),
        ("1.2.3-", NugetVersionFault::UnreadablePreRelease),
        ("1.2.3-a..b", NugetVersionFault::UnreadablePreRelease),
        ("1.2.3-01", NugetVersionFault::UnreadablePreRelease),
        ("1.2.3-a_b", NugetVersionFault::UnreadablePreRelease),
        ("1.2.3+", NugetVersionFault::UnreadableMetadata),
    ] {
        assert_eq!(
            DotnetToolVersion::try_from(stated),
            Err(NotANugetVersion {
                stated: stated.to_owned(),
                reason,
            })
        );
    }
}
