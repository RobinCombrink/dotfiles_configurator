use {
    super::*,
    configuration::{GitHubRepository, RepositoryName},
    git_reading::{ObjectKind, RepositoryFault},
    github_owner::Owner,
    member_currency::UnreadableStamp,
};

const COMMIT: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";

fn clone_directory(name: &str) -> PathBuf {
    PathBuf::from("C:\\Repositories\\Alice").join(name)
}

fn cloned(name: &str) -> SourceTree {
    SourceTree::Clone {
        repository: GitHubRepository {
            owner: Owner::try_from("Alice").expect("an owner"),
            repository: RepositoryName::from(name),
        },
        directory: clone_directory(name),
    }
}

fn unread(name: &str) -> UnreadClone {
    let clone = clone_directory(name);
    UnreadClone {
        impediment: Impediment::ActualStateUnreadable(UnreadableReason::read_failed(
            WorkspaceReadFailure::CloneUnreadable {
                clone: clone.clone(),
                error: unopenable(&clone),
            },
        )),
        clone,
    }
}

fn clone_of(name: &str) -> DeclaredClone {
    DeclaredClone::Read(cloned(name))
}

fn the_commit() -> Commit {
    Commit::try_from(COMMIT).expect("a full commit")
}

fn stamped() -> Stamp {
    Stamp::Commit(the_commit())
}

fn holding_the_commit_only_in(
    name: &str,
) -> impl Fn(&Path, &Commit) -> Result<Presence, Unreadable> {
    let holder = clone_directory(name);
    move |clone, _| match clone == holder {
        true => Ok(Presence::Present),
        false => Ok(Presence::Absent),
    }
}

#[test]
fn a_stamp_whose_commit_a_declared_clone_holds_is_attributed_to_that_workspace() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), clone_of("tools")],
        holding_the_commit_only_in("tools"),
    );

    assert!(
        matches!(
            &attribution,
            Attribution::Attributed { workspace, commit }
                if *workspace == cloned("tools") && *commit == the_commit()
        ),
        "{attribution:?}"
    );
}

#[track_caller]
fn assert_in_no_clone(attribution: &Attribution) {
    assert!(
        matches!(
            attribution,
            Attribution::NotInAnyClone { commit } if *commit == the_commit()
        ),
        "{attribution:?}"
    );
}

#[track_caller]
fn assert_undecided_for_want_of(attribution: &Attribution, names: &[&str]) {
    let Attribution::Undecided(unread) = attribution else {
        panic!("expected an undecided attribution, got {attribution:?}");
    };
    let clones: Vec<&Path> = unread.iter().map(|unread| unread.clone.as_path()).collect();
    let expected: Vec<PathBuf> = names.iter().map(|name| clone_directory(name)).collect();
    assert_eq!(clones, expected);
}

fn unopenable(clone: &Path) -> Unreadable {
    Unreadable::Repository {
        holding: clone.to_path_buf(),
        fault: RepositoryFault::OwnedByAnotherUser,
    }
}

#[test]
fn a_stamp_whose_commit_no_declared_clone_holds_is_in_no_clone() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), clone_of("tools")],
        holding_the_commit_only_in("elsewhere"),
    );

    assert_in_no_clone(&attribution);
}

#[test]
fn every_clone_that_cannot_be_opened_to_look_the_commit_up_is_named_as_deciding_nothing() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), clone_of("tools")],
        |clone, _| Err(unopenable(clone)),
    );

    assert_undecided_for_want_of(&attribution, &["dotfiles", "tools"]);
}

#[test]
fn a_stamp_found_in_one_clone_is_attributed_though_another_could_not_be_opened() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), clone_of("tools")],
        |clone, _| match clone == clone_directory("tools") {
            true => Ok(Presence::Present),
            false => Err(unopenable(clone)),
        },
    );

    assert!(
        matches!(&attribution, Attribution::Attributed { workspace, .. } if *workspace == cloned("tools")),
        "{attribution:?}"
    );
}

#[test]
fn a_stamp_naming_an_object_that_is_no_commit_is_in_no_clone() {
    let attribution = attribution_of(&stamped(), &[clone_of("dotfiles")], |_, _| {
        Ok(Presence::NotACommit {
            kind: ObjectKind::Tree,
        })
    });

    assert_in_no_clone(&attribution);
}

#[test]
fn a_declared_clone_whose_workspace_could_not_be_read_decides_no_attribution() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), DeclaredClone::Unread(unread("tools"))],
        holding_the_commit_only_in("dotfiles"),
    );

    assert_undecided_for_want_of(&attribution, &["tools"]);
}

#[test]
fn a_binary_reporting_something_other_than_its_name_and_a_commit_is_unstamped() {
    let printed = Stamp::Unreadable(UnreadableStamp::NamesNoCommit {
        printed: "rustup 1.28.2 (e4f3ad6f8 2025-04-28)".to_owned(),
    });

    let attribution = attribution_of(
        &printed,
        &[clone_of("dotfiles")],
        holding_the_commit_only_in("dotfiles"),
    );

    assert!(
        matches!(attribution, Attribution::Unstamped),
        "{attribution:?}"
    );
}

#[test]
fn a_binary_built_without_recording_its_commit_is_unstamped() {
    let attribution = attribution_of(
        &Stamp::Unrecorded,
        &[clone_of("dotfiles")],
        holding_the_commit_only_in("dotfiles"),
    );

    assert!(
        matches!(attribution, Attribution::Unstamped),
        "{attribution:?}"
    );
}

fn unclaimed(binary: &str, attribution: Attribution) -> UnclaimedBinary {
    UnclaimedBinary {
        binary: BinaryName::try_from(binary).expect("a binary name"),
        path: PathBuf::from("C:\\Users\\Alice\\.cargo\\bin").join(format!("{binary}.exe")),
        attribution,
    }
}

fn attributed() -> Attribution {
    Attribution::Attributed {
        workspace: cloned("dotfiles"),
        commit: the_commit(),
    }
}

fn in_no_clone() -> Attribution {
    Attribution::NotInAnyClone {
        commit: the_commit(),
    }
}

fn declaring(binaries: &[&str]) -> BTreeSet<BinaryName> {
    binaries
        .iter()
        .map(|binary| BinaryName::try_from(*binary).expect("a binary name"))
        .collect()
}

#[track_caller]
fn assert_decided(decided: &Decided, withdrawals: &[Withdrawal], notices: &[Notice]) {
    assert!(decided.undecided.is_empty(), "{decided:?}");
    assert_eq!(
        (decided.withdrawals.as_slice(), decided.notices.as_slice()),
        (withdrawals, notices)
    );
}

#[test]
fn a_binary_an_earlier_build_of_the_workspace_left_behind_is_planned_for_removal() {
    let decided = decided(
        vec![unclaimed("session-census", attributed())],
        &declaring(&["stop-gate"]),
    );

    assert_decided(
        &decided,
        &[Withdrawal::Remove {
            binary: BinaryName::try_from("session-census").expect("a binary name"),
            workspace: cloned("dotfiles"),
            commit: the_commit(),
        }],
        &[],
    );
}

#[test]
fn a_binary_an_earlier_build_left_behind_that_a_member_now_declares_is_not_planned_for_removal() {
    let decided = decided(
        vec![unclaimed("session-census", attributed())],
        &declaring(&["session-census"]),
    );

    assert_decided(&decided, &[], &[]);
}

#[test]
fn a_binary_built_from_a_commit_no_declared_clone_holds_is_kept_and_named_with_how_to_remove_it() {
    let binary = unclaimed("session-census", in_no_clone());
    let path = binary.path.clone();
    let decided = decided(vec![binary], &declaring(&["stop-gate"]));

    let said: Vec<String> = decided.notices.iter().map(ToString::to_string).collect();
    assert!(
        said.iter()
            .all(|notice| notice.contains("remove it with: rm")),
        "{said:?}"
    );
    assert_decided(
        &decided,
        &[],
        &[Notice::UnattributedBinary {
            path,
            binary: BinaryName::try_from("session-census").expect("a binary name"),
            commit: COMMIT.to_owned(),
        }],
    );
}

#[test]
fn a_clone_that_cannot_be_opened_to_look_up_a_commit_leaves_every_binary_undecided() {
    let decided = decided(
        vec![
            unclaimed("session-census", attributed()),
            unclaimed("reach", in_no_clone()),
            unclaimed("sweep", Attribution::Undecided(vec![unread("dotfiles")])),
        ],
        &declaring(&["stop-gate"]),
    );

    assert_eq!(decided.withdrawals, []);
    assert_eq!(decided.notices, []);
    assert_eq!(clones_named_by(&decided), [clone_directory("dotfiles")]);
}

#[test]
fn a_clone_several_binaries_wait_on_is_named_once() {
    let decided = decided(
        vec![
            unclaimed(
                "reach",
                Attribution::Undecided(vec![unread("dotfiles"), unread("tools")]),
            ),
            unclaimed("sweep", Attribution::Undecided(vec![unread("dotfiles")])),
        ],
        &declaring(&["stop-gate"]),
    );

    assert_eq!(
        clones_named_by(&decided),
        [clone_directory("dotfiles"), clone_directory("tools")]
    );
}

#[track_caller]
fn clones_named_by(decided: &Decided) -> Vec<PathBuf> {
    decided
        .undecided
        .iter()
        .map(|undecided| match undecided {
            UndecidedRemoval::CloneUnread(unread) => unread.clone.clone(),
            other => panic!("expected an unread clone, got {other:?}"),
        })
        .collect()
}

#[test]
fn an_unstamped_binary_is_left_alone_and_unnamed() {
    let decided = decided(
        vec![unclaimed("rustup", Attribution::Unstamped)],
        &declaring(&["stop-gate"]),
    );

    assert_decided(&decided, &[], &[]);
}

#[test]
fn an_image_a_swap_left_beside_a_binary_is_not_itself_a_binary() {
    let installed = BinaryName::try_from("stop-gate")
        .expect("a binary name")
        .file_name();
    let named: Vec<Option<BinaryName>> = [
        format!("{installed}.superseded"),
        format!("{installed}.incoming"),
        installed.clone(),
    ]
    .iter()
    .map(|file_name| binary_named_by(file_name))
    .collect();

    assert_eq!(
        named,
        vec![
            None,
            None,
            Some(BinaryName::try_from("stop-gate").expect("a binary name"))
        ]
    );
}
