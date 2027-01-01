use std::path::Path;

use child_answer::ask_feeding;
use child_answer::git_environment::git_command;
use git_names::Commit;
use git_seeding::{a_commit, a_repository, file_url_of, git, head_of};
use seeding::Seeding;
use seeding::rand::{Rng, RngExt};
use tempfile::TempDir;

use super::*;
use crate::unreadable::TreeFault;

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const LEDGER: &str = "ledger.txt";
const SUBMODULE: &str = "2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2";

#[track_caller]
fn stored(repository: &Path, arguments: &[&str], content: &[u8]) -> String {
    let answered = ask_feeding(
        git_command().arg("-C").arg(repository).args(arguments),
        content,
    )
    .expect("git is on PATH")
    .required()
    .expect("git stores the object");
    answered.said().expect("git speaks text").trim().to_owned()
}

#[track_caller]
fn blob_of(repository: &Path, content: &str) -> String {
    stored(
        repository,
        &["hash-object", "-w", "--stdin"],
        content.as_bytes(),
    )
}

#[track_caller]
fn staged(repository: &Path, mode: &str, object: &str, path: &str) {
    git(
        repository,
        &[
            "update-index",
            "--add",
            "--replace",
            "--cacheinfo",
            &format!("{mode},{object},{path}"),
        ],
    );
}

#[track_caller]
fn committed(repository: &Path) -> Commit {
    git(
        repository,
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "--message",
            "chore: index",
        ],
    );
    head_of(repository)
}

#[track_caller]
fn commit_of_tree(repository: &Path, tree: &str) -> Commit {
    Commit::try_from(git(repository, &["commit-tree", "-m", "chore: tree", tree]))
        .expect("git names a full commit")
}

#[track_caller]
fn tree_of<'repository>(repository: &'repository Repository, commit: &Commit) -> Tree<'repository> {
    repository
        .tree(commit)
        .expect("the store reads")
        .expect("the commit's tree")
}

#[track_caller]
fn blob_at(repository: &Path, path: &str) -> Option<Vec<u8>> {
    let opened = Repository::open(repository).expect("gix opens the repository");
    tree_of(&opened, &head_of(repository))
        .blob(path)
        .expect("the store reads")
}

#[track_caller]
fn changes_between(repository: &Path, from: &Commit, to: &Commit) -> BTreeMap<String, Change> {
    let opened = Repository::open(repository).expect("gix opens the repository");
    tree_of(&opened, from)
        .diff(&tree_of(&opened, to))
        .expect("the store reads")
}

fn object(spelled: &str) -> ObjectId {
    ObjectId::try_from(spelled).expect("a full object id")
}

fn a_repository_of_every_entry_kind(seeding: &mut Seeding) -> TempDir {
    let repository = a_repository(seeding);
    let at = repository.path();
    staged(at, "100644", &blob_of(at, "plain\n"), "notes/plain.txt");
    staged(at, "100755", &blob_of(at, "run\n"), "notes/run.sh");
    staged(at, "120000", &blob_of(at, "plain.txt"), "notes/link");
    staged(at, "160000", SUBMODULE, "vendored");
    committed(at);
    repository
}

#[test]
fn every_kind_of_entry_is_listed_beneath_its_own_path() {
    let repository = a_repository_of_every_entry_kind(&mut seeding::seeding!());
    let at = repository.path();

    let opened = Repository::open(at).expect("gix opens the repository");
    let entries = tree_of(&opened, &head_of(at))
        .entries()
        .expect("the store reads");

    let notes = git(at, &["rev-parse", "HEAD:notes"]);
    assert_eq!(
        entries,
        BTreeMap::from([
            (
                "notes".to_owned(),
                Entry::Tree(TreeId::try_from(notes).expect("a tree id"))
            ),
            (
                "notes/link".to_owned(),
                Entry::Symlink(object(&blob_of(at, "plain.txt")))
            ),
            (
                "notes/plain.txt".to_owned(),
                Entry::Blob(object(&blob_of(at, "plain\n")))
            ),
            (
                "notes/run.sh".to_owned(),
                Entry::ExecutableBlob(object(&blob_of(at, "run\n")))
            ),
            (
                "vendored".to_owned(),
                Entry::Commit(Commit::try_from(SUBMODULE).expect("a commit"))
            ),
        ])
    );
}

#[test]
fn a_commit_of_nothing_lists_no_entries() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let empty = a_commit(&mut seeding).empty().made_in(repository.path());

    let opened = Repository::open(repository.path()).expect("gix opens the repository");

    assert_eq!(
        tree_of(&opened, &empty).entries().expect("the store reads"),
        BTreeMap::new()
    );
}

#[track_caller]
fn assert_read_unchanged_under_every_mode_of_file(repository: &Path, content: &[u8]) {
    let modes = ["100644", "100755", "120000"];
    let blob = stored(repository, &["hash-object", "-w", "--stdin"], content);
    for mode in modes {
        staged(repository, mode, &blob, mode);
    }
    committed(repository);

    for mode in modes {
        assert_eq!(
            blob_at(repository, mode).as_deref(),
            Some(content),
            "{mode}"
        );
    }
}

#[test]
fn a_blob_is_read_byte_for_byte_whatever_kind_of_file_holds_it() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let mut content = vec![0; seeding.random_range(0..4_096)];
    seeding.fill_bytes(&mut content);

    assert_read_unchanged_under_every_mode_of_file(repository.path(), &content);
}

#[test]
fn a_blob_of_bytes_that_are_not_text_is_read_unchanged() {
    let repository = a_repository(&mut seeding::seeding!());

    assert_read_unchanged_under_every_mode_of_file(repository.path(), b"\0\xff\r\n\xc3");
}

#[test]
fn an_entry_is_answered_at_its_path_as_the_listing_answers_it() {
    let repository = a_repository_of_every_entry_kind(&mut seeding::seeding!());
    let opened = Repository::open(repository.path()).expect("a repository");
    let tree = tree_of(&opened, &head_of(repository.path()));
    let listed = tree.entries().expect("the entries read");

    for path in ["notes", "notes/plain.txt", "notes/link", "vendored"] {
        assert_eq!(
            tree.entry(path).expect("the entry reads").as_ref(),
            Some(&listed[path]),
            "{path}"
        );
    }
}

#[test]
fn a_path_holding_nothing_has_no_entry() {
    let repository = a_repository_of_every_entry_kind(&mut seeding::seeding!());
    let opened = Repository::open(repository.path()).expect("a repository");
    let tree = tree_of(&opened, &head_of(repository.path()));

    for absent in ["", "absent", "notes/absent", "notes/plain.txt/beneath"] {
        assert_eq!(
            tree.entry(absent).expect("the entry reads"),
            None,
            "{absent:?}"
        );
    }
}

#[test]
fn a_path_holding_no_blob_answers_none() {
    let repository = a_repository_of_every_entry_kind(&mut seeding::seeding!());

    for absent in [
        "",
        "absent.txt",
        "notes",
        "notes/",
        "notes/absent.txt",
        "notes/plain.txt/beneath",
        "Notes/plain.txt",
        "plain.txt",
        "vendored",
        "vendored/beneath",
    ] {
        assert_eq!(blob_at(repository.path(), absent), None, "{absent:?}");
    }
}

#[test]
fn a_difference_names_what_was_added_removed_and_modified() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let (before, after, kept) = (
        blob_of(at, "before\n"),
        blob_of(at, "after\n"),
        blob_of(at, "kept\n"),
    );
    staged(at, "100644", &kept, "notes/kept.txt");
    staged(at, "100644", &before, "notes/modified.txt");
    staged(at, "100644", &before, "notes/old/removed.txt");
    staged(at, "100644", &kept, "run.sh");
    let from = committed(at);
    staged(at, "100644", &after, "notes/modified.txt");
    staged(at, "100755", &kept, "run.sh");
    staged(at, "100644", &after, "notes/new/added.txt");
    git(
        at,
        &["update-index", "--force-remove", "notes/old/removed.txt"],
    );
    let to = committed(at);

    assert_eq!(
        changes_between(at, &from, &to),
        BTreeMap::from([
            (
                "notes/modified.txt".to_owned(),
                Change::Modified {
                    from: Entry::Blob(object(&before)),
                    to: Entry::Blob(object(&after)),
                }
            ),
            (
                "notes/new/added.txt".to_owned(),
                Change::Added(Entry::Blob(object(&after)))
            ),
            (
                "notes/old/removed.txt".to_owned(),
                Change::Removed(Entry::Blob(object(&before)))
            ),
            (
                "run.sh".to_owned(),
                Change::Modified {
                    from: Entry::Blob(object(&kept)),
                    to: Entry::ExecutableBlob(object(&kept)),
                }
            ),
        ])
    );
}

#[test]
fn a_renamed_file_is_one_removed_and_one_added() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let ledger = blob_of(at, "the same content\n");
    staged(at, "100644", &ledger, LEDGER);
    let from = committed(at);
    git(at, &["update-index", "--force-remove", LEDGER]);
    staged(at, "100644", &ledger, "renamed.txt");
    let to = committed(at);

    assert_eq!(
        changes_between(at, &from, &to),
        BTreeMap::from([
            (
                LEDGER.to_owned(),
                Change::Removed(Entry::Blob(object(&ledger)))
            ),
            (
                "renamed.txt".to_owned(),
                Change::Added(Entry::Blob(object(&ledger)))
            ),
        ])
    );
}

#[test]
fn a_file_giving_way_to_a_directory_is_removed_and_what_lies_beneath_is_added() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let ledger = blob_of(at, "one\n");
    staged(at, "100644", &ledger, "ledger");
    staged(at, "100644", &ledger, "ledger-old");
    let from = committed(at);
    staged(at, "100644", &ledger, "ledger/entries.txt");
    let to = committed(at);

    assert_eq!(
        changes_between(at, &from, &to),
        BTreeMap::from([
            (
                "ledger".to_owned(),
                Change::Removed(Entry::Blob(object(&ledger)))
            ),
            (
                "ledger/entries.txt".to_owned(),
                Change::Added(Entry::Blob(object(&ledger)))
            ),
        ])
    );
}

#[test]
fn equal_trees_differ_in_nothing() {
    let repository = a_repository_of_every_entry_kind(&mut seeding::seeding!());
    let head = head_of(repository.path());

    assert_eq!(
        changes_between(repository.path(), &head, &head),
        BTreeMap::new()
    );
}

#[test]
fn two_spellings_of_a_plain_files_mode_are_no_change() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let blob = object(&blob_of(at, "one\n"));
    let [from, to] = ["100664", "100644"].map(|mode| {
        let mut tree = format!("{mode} {LEDGER}\0").into_bytes();
        tree.extend_from_slice(blob.0.as_bytes());
        let stored = stored(
            at,
            &["hash-object", "-t", "tree", "-w", "--literally", "--stdin"],
            &tree,
        );
        commit_of_tree(at, &stored)
    });

    assert_eq!(changes_between(at, &from, &to), BTreeMap::new());
}

#[track_caller]
fn commit_of_an_empty_directory_never_stored(repository: &Path, name: &str) -> Commit {
    let mut tree = format!("40000 {name}\0").into_bytes();
    tree.extend_from_slice(object(EMPTY_TREE).0.as_bytes());
    let stored = stored(
        repository,
        &["hash-object", "-t", "tree", "-w", "--literally", "--stdin"],
        &tree,
    );
    commit_of_tree(repository, &stored)
}

#[test]
fn an_empty_directory_never_stored_is_listed_as_the_empty_tree() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let commit = commit_of_an_empty_directory_never_stored(at, "void");

    let opened = Repository::open(at).expect("gix opens the repository");

    assert_eq!(
        tree_of(&opened, &commit)
            .entries()
            .expect("the store reads"),
        BTreeMap::from([(
            "void".to_owned(),
            Entry::Tree(TreeId::try_from(EMPTY_TREE).expect("a tree id"))
        )])
    );
}

#[test]
fn a_directory_emptied_into_a_tree_never_stored_is_its_files_removed() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let ledger = blob_of(at, "one\n");
    staged(at, "100644", &ledger, "void/ledger.txt");
    let from = committed(at);
    let to = commit_of_an_empty_directory_never_stored(at, "void");

    assert_eq!(
        changes_between(at, &from, &to),
        BTreeMap::from([(
            "void/ledger.txt".to_owned(),
            Change::Removed(Entry::Blob(object(&ledger)))
        )])
    );
}

#[track_caller]
fn a_tree_naming_one_path_in_no_utf_8(repository: &Path, blob: &ObjectId) -> String {
    let mut tree = b"100644 \xff.txt\0".to_vec();
    tree.extend_from_slice(blob.0.as_bytes());
    stored(
        repository,
        &["hash-object", "-t", "tree", "-w", "--literally", "--stdin"],
        &tree,
    )
}

#[test]
fn a_path_that_is_not_utf_8_is_a_raw_entry_named_by_its_bytes() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let blob = object(&blob_of(at, "one\n"));
    let commit = commit_of_tree(at, &a_tree_naming_one_path_in_no_utf_8(at, &blob));

    let opened = Repository::open(at).expect("gix opens the repository");
    let listed = tree_of(&opened, &commit)
        .raw_entries()
        .expect("every path is listed");

    assert_eq!(
        listed,
        BTreeMap::from([(b"\xff.txt".to_vec(), Entry::Blob(blob))])
    );
}

#[test]
fn a_path_that_is_not_utf_8_is_unreadable_naming_its_bytes() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let blob = object(&blob_of(at, "one\n"));
    let stored = a_tree_naming_one_path_in_no_utf_8(at, &blob);
    let commit = commit_of_tree(at, &stored);

    let opened = Repository::open(at).expect("gix opens the repository");
    let refused = tree_of(&opened, &commit)
        .entries()
        .expect_err("the path is not UTF-8");

    let Unreadable::Entries {
        of,
        fault: EntriesFault::NotUtf8(error),
    } = &refused
    else {
        panic!("expected the path to be refused, got {refused:?}");
    };
    assert_eq!(of.to_string(), stored);
    assert_eq!(error.as_bytes(), b"\xff.txt");
}

#[test]
fn a_tree_whose_bytes_are_cut_short_is_unreadable_rather_than_holding_nothing() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let stored = stored(
        at,
        &["hash-object", "-t", "tree", "-w", "--literally", "--stdin"],
        b"100644 ledger.txt\0short",
    );
    let commit = commit_of_tree(at, &stored);

    let opened = Repository::open(at).expect("gix opens the repository");
    let tree = tree_of(&opened, &commit);
    let blob = tree.blob(LEDGER).expect_err("the tree is cut short");
    let entries = tree.entries().expect_err("the tree is cut short");

    assert!(
        matches!(
            &blob,
            Unreadable::Entry {
                fault: EntryFault::Store(_),
                ..
            }
        ),
        "{blob:?}"
    );
    assert!(
        matches!(
            &entries,
            Unreadable::Entries {
                fault: EntriesFault::Store(_),
                ..
            }
        ),
        "{entries:?}"
    );
}

#[track_caller]
fn a_partial_clone_of(origin: &Path, filter: &str) -> TempDir {
    git(origin, &["config", "uploadpack.allowFilter", "true"]);
    let clone = TempDir::new().expect("a directory for the clone");
    git(
        clone.path(),
        &[
            "clone",
            "--quiet",
            "--no-checkout",
            &format!("--filter={filter}"),
            &file_url_of(origin),
            ".",
        ],
    );
    clone
}

#[test]
fn what_a_partial_clone_has_not_fetched_is_told_apart_in_every_read() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    let [from, to] = ["one\n", "two\n"].map(|content| {
        a_commit(&mut seeding)
            .holding("notes/ledger.txt", content)
            .made_in(origin.path())
    });

    let rootless = a_partial_clone_of(origin.path(), "tree:0");
    let shallow = a_partial_clone_of(origin.path(), "tree:1");
    let blobless = a_partial_clone_of(origin.path(), "blob:none");
    let [rootless, shallow, blobless] = [&rootless, &shallow, &blobless]
        .map(|clone| Repository::open(clone.path()).expect("gix opens the clone"));
    let root = tree_of(&shallow, &from);
    let faults = [
        rootless.tree(&from).expect_err("no tree is fetched"),
        root.blob("notes/ledger.txt")
            .expect_err("no subtree is fetched"),
        root.entries().expect_err("no subtree is fetched"),
        root.diff(&tree_of(&shallow, &to))
            .expect_err("no subtree is fetched"),
        tree_of(&blobless, &from)
            .blob("notes/ledger.txt")
            .expect_err("no blob is fetched"),
    ];

    assert!(
        matches!(
            &faults,
            [
                Unreadable::Tree {
                    fault: TreeFault::NotFetched(_),
                    ..
                },
                Unreadable::Entry {
                    fault: EntryFault::NotFetched(_),
                    ..
                },
                Unreadable::Entries {
                    fault: EntriesFault::NotFetched(_),
                    ..
                },
                Unreadable::Difference {
                    fault: DifferenceFault::NotFetched(_),
                    ..
                },
                Unreadable::Entry {
                    fault: EntryFault::NotFetched(_),
                    ..
                },
            ]
        ),
        "{faults:?}"
    );
}

#[track_caller]
fn commit_of_a_file_never_stored(repository: &Path) -> Commit {
    let tree = stored(
        repository,
        &["mktree", "--missing"],
        format!("100644 blob {SUBMODULE}\t{LEDGER}\n").as_bytes(),
    );
    commit_of_tree(repository, &tree)
}

#[track_caller]
fn fault_reading_the_ledger(repository: &Path, commit: &Commit) -> EntryFault {
    let opened = Repository::open(repository).expect("gix opens the repository");
    let refused = tree_of(&opened, commit)
        .blob(LEDGER)
        .expect_err("the blob is missing");
    let Unreadable::Entry { fault, .. } = refused else {
        panic!("expected the entry to be unreadable, got {refused:?}");
    };
    fault
}

#[test]
fn an_object_missing_from_a_whole_repository_is_a_fault_of_its_store() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let commit = commit_of_a_file_never_stored(at);

    for promisor in [None, Some("false")] {
        if let Some(promisor) = promisor {
            git(at, &["config", "remote.origin.promisor", promisor]);
        }
        let EntryFault::Store(_) = fault_reading_the_ledger(at, &commit) else {
            panic!("expected the store to refuse with a promisor of {promisor:?}");
        };
    }
}

#[test]
fn a_remote_promising_objects_by_any_of_its_settings_marks_a_partial_clone() {
    let repository = a_repository(&mut seeding::seeding!());
    let at = repository.path();
    let commit = commit_of_a_file_never_stored(at);

    for [key, value] in [
        ["remote.origin.promisor", "true"],
        ["remote.origin.partialCloneFilter", "blob:none"],
        ["extensions.partialClone", "origin"],
    ] {
        git(at, &["config", key, value]);
        let EntryFault::NotFetched(_) = fault_reading_the_ledger(at, &commit) else {
            panic!("expected {key} to mark a partial clone");
        };
        git(at, &["config", "--unset", key]);
    }
}
