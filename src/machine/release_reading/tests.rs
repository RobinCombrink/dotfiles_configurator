use {super::*, configuration::RepositoryName, proptest::prelude::*};

fn toolbox() -> GitHubRepository {
    GitHubRepository {
        owner: github_owner::Owner::try_from("Alice").expect("an owner"),
        repository: RepositoryName::from("toolbox"),
    }
}

fn unanswered() -> octocrab::Error {
    octocrab::Error::Other {
        source: Box::new(std::io::Error::other("no release came back")),
        backtrace: std::backtrace::Backtrace::disabled(),
    }
}

#[test]
fn a_repository_answered_with_404_has_no_release_to_be_found() {
    let reading = without_a_release(&toolbox(), Some(StatusCode::NOT_FOUND), unanswered());

    assert_eq!(reading.unwrap(), None);
}

#[test]
fn a_repository_with_no_release_to_be_found_is_told_as_having_none_the_account_can_see() {
    let repository = toolbox();

    assert_eq!(
        NoReleaseSeen { repository }.to_string(),
        "Alice/toolbox has no release the account can see"
    );
}

#[test]
fn a_repository_github_never_answered_for_is_not_taken_as_having_no_release() {
    let reading = without_a_release(&toolbox(), None, unanswered());

    assert!(
        matches!(reading, Err(ReleaseReadFailure::Unasked { .. })),
        "{reading:?}"
    );
}

proptest! {
    #[test]
    fn a_repository_refused_with_anything_but_404_is_not_taken_as_having_no_release(
        code in (400_u16..600).prop_filter("404 has a rule of its own", |code| *code != 404),
    ) {
        let refused_with = StatusCode::from_u16(code).unwrap();

        let reading = without_a_release(&toolbox(), Some(refused_with), unanswered());

        prop_assert!(
            matches!(reading, Err(ReleaseReadFailure::Unasked { .. })),
            "{:?}",
            reading
        );
    }
}

#[test]
fn a_release_tagged_with_a_version_is_read_as_that_version_with_its_assets() {
    let release = release_carrying(&["tool-windows-x86_64.zip"]);

    let reading = ReleaseReading::tagged(&toolbox(), "3.2.0".to_owned(), release.assets.clone());

    assert_eq!(reading.unwrap(), release);
}

#[test]
fn a_release_tagged_with_no_version_is_refused_holding_the_tag() {
    let refusal = ReleaseReading::tagged(&toolbox(), "nightly".to_owned(), vec![]).unwrap_err();

    let ReleaseReadFailure::TaggedAnUnreadableVersion { repository, tag } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!((repository, tag.as_str()), (toolbox(), "nightly"));
}

fn release_carrying(names: &[&str]) -> ReleaseReading {
    ReleaseReading {
        version: Version::try_from("3.2.0").unwrap(),
        assets: names
            .iter()
            .map(|name| ReleaseAsset {
                name: (*name).to_owned(),
                download_url: Url::parse(&format!("https://example.invalid/{name}")).unwrap(),
            })
            .collect(),
    }
}

fn zip() -> AssetPattern {
    AssetPattern::EndsWith(".zip".to_owned())
}

#[test]
fn the_asset_a_pattern_picks_is_the_one_matching_it() {
    let release = release_carrying(&["notes.txt", "tool-windows-x86_64.zip"]);

    let matched = release.asset_matching(&zip()).unwrap();

    assert_eq!(matched.name, "tool-windows-x86_64.zip");
}

#[test]
fn a_release_carrying_nothing_the_pattern_matches_is_refused_with_what_it_does_carry() {
    let release = release_carrying(&["notes.txt"]);

    assert_eq!(
        release.asset_matching(&zip()),
        Err(NoMatchingAsset {
            release: release.clone(),
            pattern: zip(),
        })
    );
}

#[test]
fn a_release_carrying_no_assets_is_refused_with_the_release_it_read() {
    let release = release_carrying(&[]);

    assert_eq!(
        release.asset_matching(&zip()),
        Err(NoMatchingAsset {
            release: release.clone(),
            pattern: zip(),
        })
    );
}
