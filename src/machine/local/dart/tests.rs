use super::*;

const PACKAGE: &str = "coderabbit_findings";

fn commit(digit: char) -> GitCommit {
    GitCommit::try_from(digit.to_string().repeat(40).as_str()).expect("40 hexadecimal digits")
}

fn installed(depends_beyond_itself: bool) -> InstalledPackage {
    InstalledPackage {
        commit: commit('a'),
        depends_beyond_itself,
    }
}

fn lock_beside_the_package(source: &str) -> BundleLock {
    let package = |source: &str| LockedPackage {
        source: source.to_owned(),
        description: LockedDescription::Other(IgnoredAny),
    };
    BundleLock {
        packages: BTreeMap::from([
            (PACKAGE.to_owned(), package(GIT_SOURCE)),
            ("another".to_owned(), package(source)),
        ]),
    }
}

fn commit_named_in(listing: &str, name: &str) -> Result<GitCommit, DartReadFailure> {
    commit_listed(
        listing,
        &GitReferenceName::from(name),
        &GitRemoteUrl::from("https://example.invalid/findings.git"),
    )
}

#[test]
fn a_package_installed_from_the_commit_declared_is_current() {
    for depends_beyond_itself in [false, true] {
        assert_eq!(
            installed(depends_beyond_itself).judged_against(&commit('a')),
            Judgement::Settled(DartReading::Current)
        );
    }
}

#[test]
fn a_package_depending_on_nothing_beyond_itself_is_judged_by_its_directory() {
    assert_eq!(
        installed(false).judged_against(&commit('b')),
        Judgement::LeftToTheDirectory
    );
}

#[test]
fn a_package_depending_on_code_beyond_itself_is_judged_by_its_commit_alone() {
    assert_eq!(
        installed(true).judged_against(&commit('b')),
        Judgement::Settled(DartReading::Drifted(DartDrift::AtAnotherCommit {
            installed: commit('a'),
            desired: commit('b'),
        }))
    );
}

#[test]
fn a_package_depends_beyond_itself_through_another_from_git_or_a_path() {
    let name = DartPackageName::from(PACKAGE);

    assert!(lock_beside_the_package(GIT_SOURCE).depends_beyond(&name));
    assert!(lock_beside_the_package(PATH_SOURCE).depends_beyond(&name));
    assert!(!lock_beside_the_package("hosted").depends_beyond(&name));
}

#[test]
fn a_branch_names_the_commit_origin_lists_it_at() {
    let listing = format!("{}\trefs/heads/main\n", commit('a'));

    assert_eq!(commit_named_in(&listing, "main").unwrap(), commit('a'));
}

#[test]
fn a_branch_is_not_mistaken_for_one_whose_path_ends_in_its_name() {
    let listing = format!(
        "{}\trefs/heads/feature/main\n{}\trefs/heads/main\n{}\trefs/tags/old/main^{{}}\n",
        commit('a'),
        commit('b'),
        commit('c')
    );

    assert_eq!(commit_named_in(&listing, "main").unwrap(), commit('b'));
}

#[test]
fn a_name_only_other_references_end_in_is_refused() {
    let listing = format!("{}\trefs/heads/feature/main\n", commit('a'));

    let refusal = commit_named_in(&listing, "main").unwrap_err();

    let DartReadFailure::OriginHoldsNoReference { .. } = refusal else {
        panic!("{refusal:?}");
    };
}

#[test]
fn a_tag_is_named_ahead_of_a_branch_of_the_same_name() {
    let listing = format!(
        "{}\trefs/heads/v1\n{}\trefs/tags/v1\n",
        commit('a'),
        commit('b')
    );

    assert_eq!(commit_named_in(&listing, "v1").unwrap(), commit('b'));
}

#[test]
fn a_reference_spelled_in_full_names_its_own_commit() {
    let listing = format!("{}\trefs/heads/main\n", commit('a'));

    assert_eq!(
        commit_named_in(&listing, "refs/heads/main").unwrap(),
        commit('a')
    );
}

#[test]
fn an_annotated_tag_names_the_commit_it_was_made_on() {
    let listing = format!(
        "{}\trefs/tags/v1\n{}\trefs/tags/v1^{{}}\n",
        commit('a'),
        commit('b')
    );

    assert_eq!(commit_named_in(&listing, "v1").unwrap(), commit('b'));
}

#[test]
fn a_reference_origin_does_not_list_is_refused_naming_it() {
    let refusal = commit_named_in("", "no-such-branch").unwrap_err();

    let DartReadFailure::OriginHoldsNoReference { reference, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(reference, GitReferenceName::from("no-such-branch"));
}
