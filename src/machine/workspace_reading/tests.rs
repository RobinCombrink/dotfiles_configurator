use {super::*, git_reading::ObjectKind};

const COMMIT: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

pub(crate) fn an_empty_crates_fingerprint() -> Fingerprint {
    Fingerprint {
        crate_subtree: EMPTY_TREE.parse().expect("a tree id"),
        workspace_bindings: BTreeMap::new(),
        lock_closure: std::iter::empty().collect(),
        pinned_packages: Vec::new(),
        dependency_subtrees: BTreeMap::new(),
    }
}

fn found_as(presence: Presence) -> String {
    WorkspaceReadFailure::NotACommitHere {
        commit: Commit::try_from(COMMIT).expect("a full commit"),
        presence,
    }
    .to_string()
}

#[test]
fn a_commit_the_clone_does_not_hold_is_said_to_be_missing_and_nothing_more() {
    assert_eq!(
        found_as(Presence::Absent),
        format!("{COMMIT} is not in this clone")
    );
}

#[test]
fn an_id_naming_another_object_says_which_kind_it_names() {
    assert_eq!(
        found_as(Presence::NotACommit {
            kind: ObjectKind::Tree
        }),
        format!("{COMMIT} names a tree in this clone rather than a commit")
    );
}
