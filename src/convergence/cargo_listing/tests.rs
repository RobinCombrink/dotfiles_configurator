use {super::*, proptest::prelude::*};

// 2026-07-31: taken verbatim from `cargo install --list`.
const LISTING: &str = concat!(
    "ci-checks v0.1.0 (C:\\Repositories\\Personal\\dotfiles\\tools\\ci-checks):\n",
    "    ci-checks.exe\n",
    "committed v1.1.11:\n",
    "    committed.exe\n",
    "stop-gate v0.1.0 (https://github.com/RobinCombrink/dotfiles",
    "?rev=2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c#2ae2ffff):\n",
    "    stop-gate.exe\n",
);

fn url(address: &str) -> Url {
    Url::parse(address).expect("a url")
}

fn line_refused_in(listing: &str) -> String {
    match installed_crates(listing) {
        Err(UnreadableReason::ListsAnUnreadableLine { line, .. }) => line,
        read => panic!("expected an unreadable line, got {read:?}"),
    }
}

#[test]
fn a_crate_listed_at_a_version_that_cannot_be_read_is_refused_naming_its_line() {
    let heading = "toolbox vtwenty-seven (https://github.com/Alice/toolbox?rev=2ae2ffff#2ae2ffff):";

    assert_eq!(
        line_refused_in(&format!("{heading}\n    toolbox\n")),
        heading
    );
}

#[test]
fn a_crate_listed_from_a_url_that_cannot_be_read_is_refused_naming_its_line() {
    let heading = "toolbox v0.1.0 (https://git hub.com/Alice/toolbox#2ae2ffff):";

    assert_eq!(
        line_refused_in(&format!("{heading}\n    toolbox\n")),
        heading
    );
}

#[test]
fn a_binary_listed_outside_the_folder_cargo_installs_into_is_refused_naming_its_line() {
    let elsewhere = "    ../toolbox";

    assert_eq!(
        line_refused_in(&format!("toolbox v0.1.0:\n    hammer\n{elsewhere}\n")),
        elsewhere
    );
}

fn source_listed_as(source: &str) -> InstalledFrom {
    let listing = format!("toolbox v0.1.0 ({source}):\n    toolbox.exe\n");
    let [installed] = <[InstalledCrate; 1]>::try_from(
        installed_crates(&listing).expect("a listing cargo prints"),
    )
    .expect("the listing names one crate");
    installed.source
}

#[test]
fn every_crate_is_read_with_its_version_its_source_and_the_binaries_listed_beneath_it() {
    let installed = |crate_name: &str, version: &str, source, binary_file: &str| InstalledCrate {
        crate_name: PackageName::try_from(crate_name).expect("a package name"),
        version: CrateVersion::try_from(version).expect("a version"),
        source,
        binary_files: vec![BinaryFileName::named(binary_file).expect("a file name")],
    };

    assert_eq!(
        installed_crates(LISTING).expect("a listing cargo prints"),
        vec![
            installed(
                "ci-checks",
                "0.1.0",
                InstalledFrom::Path(
                    "C:\\Repositories\\Personal\\dotfiles\\tools\\ci-checks".to_owned()
                ),
                "ci-checks.exe",
            ),
            installed(
                "committed",
                "1.1.11",
                InstalledFrom::Registry,
                "committed.exe",
            ),
            installed(
                "stop-gate",
                "0.1.0",
                InstalledFrom::Git(GitSource {
                    listed: url("https://github.com/RobinCombrink/dotfiles\
                         ?rev=2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c"),
                    commit: "2ae2ffff".to_owned(),
                }),
                "stop-gate.exe",
            ),
        ]
    );
}

#[test]
fn a_git_source_names_its_repository_without_the_revision_asked_for() {
    let source = GitSource {
        listed: url("https://github.com/Alice/dotfiles?rev=2ae2ffff"),
        commit: "2ae2ffff".to_owned(),
    };

    assert_eq!(source.repository_url(), "https://github.com/Alice/dotfiles");
}

#[test]
fn a_folder_whose_name_holds_a_hash_is_read_as_a_folder() {
    assert_eq!(
        source_listed_as("C:\\code\\c#\\toolbox"),
        InstalledFrom::Path("C:\\code\\c#\\toolbox".to_owned())
    );
}

#[test]
fn a_folder_whose_name_ends_in_a_bracket_keeps_it() {
    assert_eq!(
        source_listed_as("C:\\code\\tool (fork)"),
        InstalledFrom::Path("C:\\code\\tool (fork)".to_owned())
    );
}

proptest! {
    #[test]
    fn any_text_is_read_or_refused(listing in any::<String>()) {
        let _answered = installed_crates(&listing);
    }

    #[test]
    fn a_listing_with_a_damaged_heading_is_refused_naming_the_line(
        damaged in any::<prop::sample::Index>(),
        damage in "[a-z][a-z ]{0,20}",
    ) {
        let headings: Vec<&str> = LISTING.lines().filter(|line| !line.starts_with(' ')).collect();
        let listing = LISTING.replace(damaged.get(&headings), &damage);

        let read = installed_crates(&listing);

        prop_assert!(
            matches!(&read, Err(UnreadableReason::ListsAnUnreadableLine { line, .. }) if *line == damage),
            "{:?}",
            read
        );
    }
}
