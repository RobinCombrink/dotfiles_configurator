use {super::*, proptest::prelude::*, regex::Regex};

fn pattern_of<T: JsonSchema>() -> Regex {
    let schema = schemars::schema_for!(T);
    let pattern = schema
        .get("pattern")
        .and_then(serde_json::Value::as_str)
        .expect("the schema states a pattern");
    Regex::new(pattern).expect("a pattern")
}

const RESEMBLING_A_VERSION: &str =
    r"[0-9]{1,2}(\.[0-9]{1,2}){1,3}(-[01ab. -]{0,5})?(\+[01ab. +-]{0,5})?";

proptest! {
    #[test]
    fn the_crate_version_pattern_admits_exactly_the_versions_a_crate_version_admits(
        stated in RESEMBLING_A_VERSION,
    ) {
        prop_assert_eq!(
            pattern_of::<CrateVersion>().is_match(&stated),
            CrateVersion::try_from(stated.as_str()).is_ok()
        );
    }

    #[test]
    fn the_flutter_version_pattern_admits_exactly_the_versions_a_flutter_version_admits(
        stated in RESEMBLING_A_VERSION,
    ) {
        prop_assert_eq!(
            pattern_of::<FlutterVersion>().is_match(&stated),
            FlutterVersion::try_from(stated.as_str()).is_ok()
        );
    }
}

#[test]
fn the_crate_version_pattern_refuses_what_only_resembles_a_semantic_version() {
    let pattern = pattern_of::<CrateVersion>();

    for stated in [
        "01.2.3",
        "1.2.3-a..b",
        "1.2.3+a b",
        "1.2.3-01",
        "1.2.3-",
        "1.2",
    ] {
        assert!(!pattern.is_match(stated), "{stated}");
    }
}

#[test]
fn a_dotnet_tool_named_in_another_case_is_the_same_tool() {
    let named = ["dotnet-stryker", "Dotnet-Stryker", "csharp-ls"].map(DotnetToolId::from);

    assert_eq!(
        std::collections::BTreeSet::from(named),
        ["dotnet-stryker", "csharp-ls"]
            .map(DotnetToolId::from)
            .into()
    );
}

#[test]
fn the_crate_version_pattern_admits_a_pre_release_and_build_metadata() {
    let pattern = pattern_of::<CrateVersion>();

    for stated in ["0.0.0", "1.2.3-rc.1", "1.2.3-0a", "1.2.3+001", "1.2.3--"] {
        assert!(pattern.is_match(stated), "{stated}");
    }
}
