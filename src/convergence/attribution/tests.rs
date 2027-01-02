use {
    super::*,
    configuration::{GitHubRepository, RepositoryName},
    git_reading::{ObjectKind, RepositoryFault},
    github_owner::Owner,
    member_currency::UnreadableStamp,
};

const COMMIT: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";

fn cloned(name: &str) -> SourceTree {
    SourceTree::Clone {
        repository: GitHubRepository {
            owner: Owner::try_from("Alice").expect("an owner"),
            repository: RepositoryName::from(name),
        },
        directory: PathBuf::from("C:\\Repositories\\Alice").join(name),
    }
}

fn clone_of(name: &str) -> DeclaredClone {
    DeclaredClone::Read(cloned(name))
}

fn stamped() -> Stamp {
    Stamp::Commit(Commit::try_from(COMMIT).expect("a full commit"))
}

fn holding_the_commit_only_in(
    name: &str,
) -> impl Fn(&Path, &Commit) -> Result<Presence, Unreadable> {
    let holder = PathBuf::from("C:\\Repositories\\Alice").join(name);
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

    assert_eq!(
        attribution,
        Attribution::Attributed {
            workspace: cloned("tools"),
            commit: Commit::try_from(COMMIT).expect("a full commit"),
        }
    );
}

#[test]
fn a_stamp_whose_commit_no_declared_clone_holds_is_in_no_clone() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), clone_of("tools")],
        holding_the_commit_only_in("elsewhere"),
    );

    assert_eq!(
        attribution,
        Attribution::NotInAnyClone {
            commit: Commit::try_from(COMMIT).expect("a full commit"),
        }
    );
}

#[test]
fn a_clone_that_cannot_be_opened_to_look_the_commit_up_decides_no_attribution() {
    let attribution = attribution_of(&stamped(), &[clone_of("dotfiles")], |clone, _| {
        Err(Unreadable::Repository {
            holding: clone.to_path_buf(),
            fault: RepositoryFault::OwnedByAnotherUser,
        })
    });

    assert_eq!(attribution, Attribution::CloneUnreadable);
}

#[test]
fn a_stamp_naming_an_object_that_is_no_commit_is_in_no_clone() {
    let attribution = attribution_of(&stamped(), &[clone_of("dotfiles")], |_, _| {
        Ok(Presence::NotACommit {
            kind: ObjectKind::Tree,
        })
    });

    assert_eq!(attribution, in_no_clone());
}

#[test]
fn a_declared_clone_whose_workspace_could_not_be_read_decides_no_attribution() {
    let attribution = attribution_of(
        &stamped(),
        &[clone_of("dotfiles"), DeclaredClone::Unread],
        holding_the_commit_only_in("dotfiles"),
    );

    assert_eq!(attribution, Attribution::CloneUnreadable);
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

    assert_eq!(attribution, Attribution::Unstamped);
}

#[test]
fn a_binary_built_without_recording_its_commit_is_unstamped() {
    let attribution = attribution_of(
        &Stamp::Unrecorded,
        &[clone_of("dotfiles")],
        holding_the_commit_only_in("dotfiles"),
    );

    assert_eq!(attribution, Attribution::Unstamped);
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
        commit: Commit::try_from(COMMIT).expect("a full commit"),
    }
}

fn in_no_clone() -> Attribution {
    Attribution::NotInAnyClone {
        commit: Commit::try_from(COMMIT).expect("a full commit"),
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
fn an_attributed_binary_no_member_declares_is_withdrawn() {
    let decided = decided(
        vec![unclaimed("session-census", attributed())],
        &declaring(&["stop-gate"]),
    );

    assert_decided(
        &decided,
        &[Withdrawal::Remove {
            binary: BinaryName::try_from("session-census").expect("a binary name"),
            workspace: cloned("dotfiles"),
            commit: Commit::try_from(COMMIT).expect("a full commit"),
        }],
        &[],
    );
}

#[test]
fn an_attributed_binary_a_member_declares_is_kept() {
    let decided = decided(
        vec![unclaimed("session-census", attributed())],
        &declaring(&["session-census"]),
    );

    assert_decided(&decided, &[], &[]);
}

#[test]
fn a_binary_in_no_clone_is_kept_and_named_with_its_stamp() {
    let binary = unclaimed("session-census", in_no_clone());
    let path = binary.path.clone();
    let decided = decided(vec![binary], &declaring(&["stop-gate"]));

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
fn an_unreadable_clone_beside_any_binary_decides_nothing_for_every_binary() {
    let decided = decided(
        vec![
            unclaimed("session-census", attributed()),
            unclaimed("reach", in_no_clone()),
            unclaimed("sweep", Attribution::CloneUnreadable),
        ],
        &declaring(&["stop-gate"]),
    );

    assert_decided(&decided, &[], &[]);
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
