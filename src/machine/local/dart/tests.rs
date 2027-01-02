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

fn from_git(commit: &str) -> String {
    format!(
        "    description:\n      path: \"tools/findings\"\n      ref: main\n      resolved-ref: \
         \"{commit}\"\n      url: \"https://example.invalid/findings.git\"\n    source: git\n"
    )
}

const FROM_A_HOST: &str = "    description:\n      name: another\n      sha256: \"0d1b\"\n      \
                           url: \"https://pub.dev\"\n    source: hosted\n";
const FROM_A_PATH: &str =
    "    description:\n      path: \"../another\"\n      relative: true\n    source: path\n";
const FROM_THE_SDK: &str = "    description: flutter\n    source: sdk\n";

fn lock_holding(package: &str, another: &str) -> Result<BundleLock, DartReadFailure> {
    BundleLock::decoded(
        Path::new(LOCK_FILE),
        &format!(
            "packages:\n  {PACKAGE}:\n    dependency: \"direct main\"\n{package}    version: \
             \"1.0.0\"\n  another:\n    dependency: transitive\n{another}    version: \"2.0.0\"\n"
        ),
    )
}

fn installed_from(package: &str) -> Installed {
    lock_holding(package, FROM_A_HOST)
        .unwrap()
        .installed_from(
            Path::new(LOCK_FILE),
            &DartPackageName::from(PACKAGE),
            &GitRemoteUrl::from("https://example.invalid/findings.git"),
            &RepositorySubdirectory::from("tools/findings"),
        )
        .unwrap()
}

fn commit_named_in(listing: &str, name: &str) -> Result<GitCommit, DartReadFailure> {
    commit_listed(
        &OriginReferences::listed_in(listing),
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
fn a_package_left_to_its_directory_is_current_where_the_directory_is_the_same_at_both_commits() {
    let tree = |digit: &str| TreeId::try_from(digit.repeat(40).as_str()).expect("a tree id");

    let [unchanged, changed] = [tree("1"), tree("2")].map(|desired| {
        let directories = Directories {
            installed: tree("1"),
            desired,
        };
        installed(false).compared_by_directory(&directories, &commit('b'))
    });

    assert_eq!(unchanged, DartReading::Current);
    assert_eq!(
        changed,
        DartReading::Drifted(DartDrift::AtAnotherCommit {
            installed: commit('a'),
            desired: commit('b'),
        })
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

    let depends_beyond_with = |another: &str| {
        lock_holding(&from_git(commit('a').as_str()), another)
            .unwrap()
            .depends_beyond(&name)
    };

    assert!(depends_beyond_with(&from_git(commit('b').as_str())));
    assert!(depends_beyond_with(FROM_A_PATH));
    assert!(!depends_beyond_with(FROM_A_HOST));
    assert!(!depends_beyond_with(FROM_THE_SDK));
}

#[test]
fn a_package_locked_to_the_declared_repository_is_installed_from_the_commit_it_resolved() {
    assert_eq!(
        installed_from(&from_git(commit('a').as_str())),
        Installed::FromTheDeclaredSource(commit('a'))
    );
}

#[test]
fn a_package_locked_to_a_source_other_than_git_is_installed_from_elsewhere() {
    for (locked, source) in [
        (FROM_A_HOST, OtherSource::Hosted),
        (FROM_A_PATH, OtherSource::Path),
        (FROM_THE_SDK, OtherSource::Sdk),
    ] {
        assert_eq!(installed_from(locked), Installed::FromElsewhere(source));
    }
}

#[test]
fn a_lock_naming_a_source_pub_does_not_have_is_refused() {
    let refused = lock_holding(
        &from_git(commit('a').as_str()),
        "    description: somewhere\n    source: elsewhere\n",
    );

    assert!(
        matches!(refused, Err(DartReadFailure::LockUnparsed { .. })),
        "{refused:?}"
    );
}

#[test]
fn a_lock_is_refused_when_the_git_entry_of_any_package_in_it_is_damaged() {
    let whole = from_git(commit('b').as_str());
    let without_its_url: String = whole
        .split_inclusive('\n')
        .filter(|line| !line.trim_start().starts_with("url:"))
        .collect();
    assert_ne!(without_its_url, whole);
    for damaged in [without_its_url, from_git("bbbb")] {
        for refused in [
            lock_holding(&damaged, &whole),
            lock_holding(&whole, &damaged),
        ] {
            assert!(
                matches!(refused, Err(DartReadFailure::LockUnparsed { .. })),
                "{damaged} was accepted: {refused:?}"
            );
        }
    }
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
