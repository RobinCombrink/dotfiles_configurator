use {super::*, configuration::RepositoryName, github_owner::Owner, proptest::prelude::*};

const EARLIER: &str = "0c532c68bd883d1e6b002ad5bb1f40aa2ed70f66";
const LATER: &str = "e54928664eb4222b2ea79c7ef56126c5c58c7e01";

fn file(binary: &str) -> BinaryFileName {
    let file_name = BinaryName::try_from(binary)
        .expect("a binary name")
        .file_name();
    BinaryFileName::named(&file_name).expect("a file name")
}

fn listed(header: &str, binaries: &[&str]) -> String {
    let mut lines = format!("{header}\n");
    for binary in binaries {
        lines.push_str(&format!("    {}\n", file(binary)));
    }
    lines
}

fn listing_of_two_disjoint_records_of_one_member() -> String {
    [
        listed("committed v1.1.11:", &["committed"]),
        listed(
            &format!(
                "session-mining v0.1.0 \
                 (https://Alice@github.com/Alice/dotfiles?rev={EARLIER}#0c532c68):"
            ),
            &["session-census", "reach"],
        ),
        listed(
            &format!(
                "session-mining v0.1.0 \
                 (https://Alice@github.com/Alice/dotfiles?rev={LATER}#e5492866):"
            ),
            &["sweep", "tool-use-statistics"],
        ),
        listed(
            "stop-gate v0.1.0 (C:\\Repositories\\Alice\\dotfiles\\tools\\stop-gate):",
            &["stop-gate"],
        ),
    ]
    .concat()
}

#[test]
fn only_git_records_are_read_each_with_the_binaries_listed_beneath_it() {
    let records = install_records(&listing_of_two_disjoint_records_of_one_member())
        .expect("a listing cargo prints");

    let read: Vec<(String, Vec<BinaryFileName>)> = records
        .iter()
        .map(|record| (record.crate_name.to_string(), record.binary_files.clone()))
        .collect();
    assert_eq!(
        read,
        vec![
            (
                "session-mining".to_owned(),
                vec![file("session-census"), file("reach")]
            ),
            (
                "session-mining".to_owned(),
                vec![file("sweep"), file("tool-use-statistics")]
            ),
        ]
    );
}

#[test]
fn a_record_is_specified_by_its_whole_source_so_that_two_of_one_package_are_told_apart() {
    let records = install_records(&listing_of_two_disjoint_records_of_one_member())
        .expect("a listing cargo prints");

    assert_eq!(
        records[0].specification(),
        format!("git+https://Alice@github.com/Alice/dotfiles?rev={EARLIER}#session-mining@0.1.0")
    );
}

fn repository(owner: &str, name: &str) -> GitHubRepository {
    GitHubRepository {
        owner: Owner::try_from(owner).expect("an owner"),
        repository: RepositoryName::from(name),
    }
}

fn untracked_crates(listing: &str, repositories: &[GitHubRepository]) -> Vec<String> {
    untracked(
        install_records(listing).expect("a listing cargo prints"),
        repositories,
    )
    .iter()
    .map(|withdrawal| match withdrawal {
        Withdrawal::Untrack { record, workspace } => {
            format!("{} from {workspace}", record.crate_name)
        }
        other => panic!("expected only untracking, got {other:?}"),
    })
    .collect()
}

#[test]
fn every_git_record_of_a_declared_workspace_repository_is_untracked() {
    assert_eq!(
        untracked_crates(
            &listing_of_two_disjoint_records_of_one_member(),
            &[repository("Alice", "dotfiles")]
        ),
        vec![
            "session-mining from Alice/dotfiles".to_owned(),
            "session-mining from Alice/dotfiles".to_owned()
        ]
    );
}

#[test]
fn a_record_fetched_through_another_account_is_still_untracked() {
    let listing = listed(
        &format!(
            "stop-gate v0.1.0 (https://Bob@github.com/Alice/dotfiles.git?rev={LATER}#e5492866):"
        ),
        &["stop-gate"],
    );

    assert_eq!(
        untracked_crates(&listing, &[repository("Alice", "dotfiles")]),
        vec!["stop-gate from Alice/dotfiles".to_owned()]
    );
}

#[test]
fn a_record_of_a_repository_no_workspace_declares_is_left_with_cargo() {
    assert_eq!(
        untracked_crates(
            &listing_of_two_disjoint_records_of_one_member(),
            &[repository("Bob", "tools")]
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_binary_cargo_records_is_not_planned_for_removal() {
    let claimed = claimed_binary_files(&listing_of_two_disjoint_records_of_one_member());

    assert_eq!(
        claimed,
        BTreeSet::from([
            file("committed"),
            file("session-census"),
            file("reach"),
            file("sweep"),
            file("tool-use-statistics"),
            file("stop-gate"),
        ])
    );
}

fn a_source() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        "[a-z]{1,8}".prop_map(|folder| format!(" (C:\\code\\{folder})")),
        "[a-z]{1,8}"
            .prop_map(|name| format!(" (https://github.com/Alice/{name}?rev=0c532c6#0c532c6)")),
    ]
}

fn a_record() -> impl Strategy<Value = String> {
    (
        "[a-z][a-z0-9-]{0,8}",
        a_source(),
        prop::collection::vec("[a-z][a-z0-9_-]{0,8}", 0..4),
    )
        .prop_map(|(name, source, binaries)| {
            let binaries: Vec<&str> = binaries.iter().map(String::as_str).collect();
            listed(&format!("{name} v0.1.0{source}:"), &binaries)
        })
}

proptest! {
    #[test]
    fn the_readers_of_one_listing_agree_on_what_it_holds(
        records in prop::collection::vec(a_record(), 0..6),
    ) {
        let listing = records.concat();
        let installed = installed_crates(&listing).expect("a listing cargo prints");

        let from_git: Vec<(PackageName, Vec<BinaryFileName>)> = installed
            .iter()
            .filter(|installed| matches!(installed.source, InstalledFrom::Git(_)))
            .map(|installed| (installed.crate_name.clone(), installed.binary_files.clone()))
            .collect();
        let recorded: Vec<(PackageName, Vec<BinaryFileName>)> = install_records(&listing)
            .expect("a listing cargo prints")
            .into_iter()
            .map(|record| (record.crate_name, record.binary_files))
            .collect();
        let owned: BTreeSet<BinaryFileName> = installed
            .into_iter()
            .flat_map(|installed| installed.binary_files)
            .collect();

        prop_assert_eq!(recorded, from_git);
        prop_assert_eq!(claimed_binary_files(&listing), owned);
    }
}
