use std::error::Error;
use std::path::{Path, PathBuf};

use child_answer::ask_feeding;
use child_answer::git_environment::git_command;
use git_names::BranchName;
use git_seeding::{
    DEFAULT_BRANCH, a_commit, a_committed_repository, a_repository,
    a_repository_cloned_from_a_bare_origin, file_url_of, git, head_of, initialised,
};
use seeding::rand::RngExt;
use seeding::{Seeding, a_file_name};
use tempfile::TempDir;

use super::*;
use crate::{MergeBaseFault, RevisionFault};

const NOWHERE: &str = "2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2";

#[track_caller]
fn opened_at(directory: &Path) -> Repository {
    Repository::open(directory).expect("gix opens the repository")
}

#[track_caller]
fn resolved(directory: &Path, revision: &Revision) -> Option<Commit> {
    opened_at(directory)
        .resolve(revision)
        .expect("the store reads")
}

fn branch(name: &str) -> Revision {
    Revision::Branch(BranchName::try_from(name).expect("a branch name"))
}

fn reference(name: &str) -> RefName {
    RefName::try_from(name).expect("a ref")
}

fn commit(name: &str) -> Commit {
    Commit::try_from(name).expect("a full commit")
}

fn generations_before_head(generations: u32) -> Revision {
    Revision::Ancestor {
        of: Box::new(Revision::Head),
        generations: NonZeroU32::new(generations).expect("at least one generation"),
    }
}

fn loose_object(repository: &Path, object: &Commit) -> PathBuf {
    let (directory, file) = object.as_str().split_at(2);
    repository.join(".git/objects").join(directory).join(file)
}

#[track_caller]
fn forgotten(repository: &Path, object: &Commit) {
    let stored = loose_object(repository, object);
    git_writable(&stored);
    std::fs::remove_file(stored).expect("the loose object is removed");
}

#[cfg(windows)]
#[expect(
    clippy::permissions_set_readonly_false,
    reason = "Windows alone refuses to remove a read-only file, and has no mode bits to widen"
)]
fn git_writable(stored: &Path) {
    let mut permissions = std::fs::metadata(stored)
        .expect("the loose object is there")
        .permissions();
    permissions.set_readonly(false);
    std::fs::set_permissions(stored, permissions).expect("the loose object becomes writable");
}

#[cfg(not(windows))]
fn git_writable(_stored: &Path) {}

fn two_commits(seeding: &mut Seeding) -> (TempDir, Commit, Commit) {
    let repository = a_repository(seeding);
    let first = a_commit(seeding).made_in(repository.path());
    let second = a_commit(seeding).made_in(repository.path());
    (repository, first, second)
}

#[test]
fn a_repository_is_opened_from_a_directory_beneath_it() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let head = a_commit(&mut seeding)
        .touching("notes/deep/ledger.txt")
        .made_in(repository.path());

    assert_eq!(
        resolved(&repository.path().join("notes/deep"), &Revision::Head),
        Some(head)
    );
}

#[test]
fn a_repository_is_opened_at_its_own_directory_whether_it_has_a_worktree_or_is_bare() {
    let mut seeding = seeding::seeding!();
    let cloned = a_repository_cloned_from_a_bare_origin(&mut seeding);
    let linked = a_worktree_linked_to(cloned.path());

    let heads = [cloned.path(), cloned.origin(), linked.path()].map(|directory| {
        Repository::open_at(directory)
            .expect("a repository is there")
            .resolve(&Revision::Head)
            .expect("the store reads")
    });

    assert_eq!(heads, [cloned.path(); 3].map(|clone| Some(head_of(clone))));
}

#[test]
fn a_directory_that_is_no_repository_is_unreadable_at_itself_though_one_encloses_it() {
    let mut seeding = seeding::seeding!();
    let enclosing = a_committed_repository(&mut seeding);
    let missing = enclosing.path().join("missing");
    let damaged = enclosing.path().join("damaged");
    std::fs::create_dir_all(&missing).expect("a directory of no repository");
    std::fs::create_dir_all(damaged.join(".git")).expect("an empty git directory");

    for directory in [missing, damaged] {
        let refused = Repository::open_at(&directory).expect_err("no repository is there");

        let Unreadable::Repository {
            holding,
            fault: RepositoryFault::Store(_),
        } = &refused
        else {
            panic!("expected the directory to be refused, got {refused:?}");
        };
        assert_eq!(holding, &directory);
    }
}

fn a_worktree_linked_to(repository: &Path) -> TempDir {
    let linked = TempDir::new().expect("a directory for the worktree");
    git(
        repository,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "invoices",
            &linked.path().to_string_lossy(),
        ],
    );
    linked
}

#[test]
fn a_linked_worktree_reads_its_own_head() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    let linked = a_worktree_linked_to(repository.path());
    let there = a_commit(&mut seeding)
        .touching("notes/ledger.txt")
        .made_in(linked.path());

    assert_eq!(
        resolved(&linked.path().join("notes"), &Revision::Head),
        Some(there)
    );
}

#[test]
fn a_linked_worktree_reads_the_branches_of_the_repository_it_shares() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    let linked = a_worktree_linked_to(repository.path());
    let here = a_commit(&mut seeding).made_in(repository.path());

    assert_eq!(resolved(linked.path(), &branch(DEFAULT_BRANCH)), Some(here));
}

#[test]
fn a_directory_in_no_repository_is_unreadable_naming_the_directory() {
    let nowhere = TempDir::new().expect("a directory in no repository");

    let refused = Repository::open(nowhere.path()).expect_err("no repository is found");

    let Unreadable::Repository {
        holding,
        fault: RepositoryFault::Absent(_),
    } = &refused
    else {
        panic!("expected no repository to be there, got {refused:?}");
    };
    assert_eq!(holding, nowhere.path());
}

#[test]
fn a_directory_in_no_repository_hands_over_the_error_gix_raised() {
    let nowhere = TempDir::new().expect("a directory in no repository");

    let refused = Repository::open(nowhere.path()).expect_err("no repository is found");

    let raised = refused
        .source()
        .and_then(Error::source)
        .expect("what gix raised");
    assert!(raised.is::<gix::Error>(), "{raised:?}");
}

#[test]
fn a_repository_keeping_its_references_in_a_reftable_is_unreadable() {
    let repository = TempDir::new().expect("a directory for the repository");
    git(
        repository.path(),
        &["init", "--quiet", "--ref-format=reftable"],
    );

    let refused = Repository::open(repository.path()).expect_err("a reftable is refused");

    let Unreadable::Repository {
        fault: RepositoryFault::ReferenceStorage { named },
        ..
    } = &refused
    else {
        panic!("expected the reference storage to be refused, got {refused:?}");
    };
    assert_eq!(named, "reftable");
}

#[test]
fn a_repository_naming_files_as_its_reference_storage_opens() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    git(
        repository.path(),
        &["config", "core.repositoryFormatVersion", "1"],
    );
    git(
        repository.path(),
        &["config", "extensions.refStorage", "files"],
    );

    assert_eq!(
        resolved(repository.path(), &Revision::Head),
        Some(head_of(repository.path()))
    );
}

#[test]
fn a_repository_of_sha_256_objects_is_unreadable() {
    let repository = TempDir::new().expect("a directory for the repository");
    git(
        repository.path(),
        &["init", "--quiet", "--object-format=sha256"],
    );

    let refused = Repository::open(repository.path()).expect_err("SHA-256 is refused");

    let Unreadable::Repository {
        fault: RepositoryFault::Store(_),
        ..
    } = &refused
    else {
        panic!("expected the store to refuse, got {refused:?}");
    };
}

#[test]
fn a_fault_hands_over_the_error_gix_raised() {
    let repository = TempDir::new().expect("a directory for the repository");
    git(
        repository.path(),
        &["init", "--quiet", "--object-format=sha256"],
    );

    let refused = Repository::open(repository.path()).expect_err("SHA-256 is refused");

    let fault = refused.source().expect("the fault");
    let raised = fault.source().expect("what gix raised");
    assert!(raised.is::<gix::Error>(), "{raised:?}");
}

#[test]
fn each_kind_of_revision_resolves_to_the_commit_it_names() {
    let (repository, first, second) = two_commits(&mut seeding::seeding!());
    git(
        repository.path(),
        &["update-ref", "refs/keep/first", first.as_str()],
    );

    let named = [
        Revision::Commit(first.clone()),
        Revision::Ref(reference("refs/keep/first")),
        generations_before_head(1),
        branch(DEFAULT_BRANCH),
        Revision::Head,
    ]
    .map(|revision| resolved(repository.path(), &revision));

    assert_eq!(
        named,
        [
            Some(first.clone()),
            Some(first.clone()),
            Some(first),
            Some(second.clone()),
            Some(second)
        ]
    );
}

#[test]
fn an_ancestor_is_the_commit_that_many_back_until_the_history_ends() {
    let mut seeding = seeding::seeding!();
    let repository = a_repository(&mut seeding);
    let length = seeding.random_range(1..=20_usize);
    let parents: Vec<Vec<usize>> = (0..length)
        .map(|at| at.checked_sub(1).into_iter().collect())
        .collect();
    let line: Vec<(u32, &[usize])> = (0..).zip(parents.iter().map(Vec::as_slice)).collect();
    let mut commits = a_history_of(repository.path(), &line);
    commits.reverse();
    let opened = opened_at(repository.path());

    for (back, generations) in (1..=length + 2).zip(1..) {
        let ancestor = Revision::Ancestor {
            of: Box::new(Revision::Commit(commits[0].clone())),
            generations: NonZeroU32::new(generations).expect("at least one generation"),
        };
        assert_eq!(
            opened.resolve(&ancestor).expect("the store reads"),
            commits.get(back).cloned(),
            "{back} back over {length} commits"
        );
    }
}

#[test]
fn an_ancestor_of_a_merge_is_found_along_its_first_parent() {
    let mut seeding = seeding::seeding!();
    let (repository, first, second) = two_commits(&mut seeding);
    git(
        repository.path(),
        &["switch", "--quiet", "--create", "side", first.as_str()],
    );
    a_commit(&mut seeding).made_in(repository.path());
    git(repository.path(), &["switch", "--quiet", DEFAULT_BRANCH]);
    git(
        repository.path(),
        &["merge", "--quiet", "--no-edit", "side"],
    );

    assert_eq!(
        resolved(repository.path(), &generations_before_head(1)),
        Some(second)
    );
    assert_eq!(
        resolved(repository.path(), &generations_before_head(2)),
        Some(first)
    );
}

#[test]
fn an_annotated_tag_resolves_to_the_commit_beneath_every_tag() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    git(repository.path(), &["tag", "-a", "-m", "inner", "inner"]);
    git(
        repository.path(),
        &["tag", "-a", "-m", "outer", "outer", "inner"],
    );

    assert_eq!(
        resolved(
            repository.path(),
            &Revision::Ref(reference("refs/tags/outer"))
        ),
        Some(head_of(repository.path()))
    );
}

#[test]
fn a_branch_whose_head_has_no_commit_yet_resolves_to_none() {
    let repository = a_repository(&mut seeding::seeding!());

    assert_eq!(resolved(repository.path(), &Revision::Head), None);
}

#[test]
fn a_revision_naming_nothing_resolves_to_none() {
    let (repository, _, _) = two_commits(&mut seeding::seeding!());
    git(
        repository.path(),
        &["symbolic-ref", "refs/keep/dangling", "refs/heads/gone"],
    );

    for absent in [
        Revision::Commit(commit(NOWHERE)),
        branch("gone"),
        branch("main/beneath"),
        Revision::Ref(reference("refs/heads")),
        Revision::Ref(reference("refs/heads/.hidden")),
        Revision::Ref(reference("refs/keep/dangling")),
        generations_before_head(2),
        Revision::Ancestor {
            of: Box::new(branch("gone")),
            generations: NonZeroU32::MIN,
        },
    ] {
        assert_eq!(resolved(repository.path(), &absent), None, "{absent}");
    }
}

#[test]
fn a_revision_naming_an_object_that_is_no_commit_resolves_to_none() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let tree = git(repository.path(), &["rev-parse", "HEAD^{tree}"]);
    git(repository.path(), &["update-ref", "refs/keep/tree", &tree]);

    assert_eq!(
        resolved(
            repository.path(),
            &Revision::Ref(reference("refs/keep/tree"))
        ),
        None
    );
    assert_eq!(
        resolved(repository.path(), &Revision::Commit(commit(&tree))),
        None
    );
}

#[test]
fn an_ancestor_past_where_a_shallow_clone_stops_resolves_to_none() {
    let (origin, _, second) = two_commits(&mut seeding::seeding!());
    let shallow = TempDir::new().expect("a directory for the clone");
    git(
        shallow.path(),
        &[
            "clone",
            "--quiet",
            "--depth=1",
            &file_url_of(origin.path()),
            ".",
        ],
    );

    assert_eq!(resolved(shallow.path(), &Revision::Head), Some(second));
    assert_eq!(resolved(shallow.path(), &generations_before_head(1)), None);
}

#[test]
fn a_missing_parent_is_unreadable_rather_than_the_end_of_the_history() {
    let mut seeding = seeding::seeding!();
    let (repository, _, second) = two_commits(&mut seeding);
    a_commit(&mut seeding).made_in(repository.path());
    forgotten(repository.path(), &second);

    let refused = opened_at(repository.path())
        .resolve(&generations_before_head(2))
        .expect_err("the history is broken");

    let Unreadable::Revision {
        revision: read,
        fault: RevisionFault::Store(_),
    } = &refused
    else {
        panic!("expected the store to refuse, got {refused:?}");
    };
    assert_eq!(read, &generations_before_head(2));
}

#[test]
fn a_branch_whose_commit_is_missing_is_unreadable_rather_than_absent() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    forgotten(repository.path(), &head_of(repository.path()));

    let refused = opened_at(repository.path())
        .resolve(&branch(DEFAULT_BRANCH))
        .expect_err("the branch's commit is gone");

    let Unreadable::Revision {
        fault: RevisionFault::Store(_),
        ..
    } = &refused
    else {
        panic!("expected the store to refuse, got {refused:?}");
    };
}

#[test]
fn a_ref_answers_the_object_it_points_at_without_peeling_a_tag() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    git(repository.path(), &["tag", "-a", "-m", "release", "v1"]);
    let tag = git(repository.path(), &["rev-parse", "refs/tags/v1"]);
    assert_ne!(tag, head_of(repository.path()).to_string());

    let opened = opened_at(repository.path());
    let read = |name: &str| {
        opened
            .reference(&reference(name))
            .expect("the store reads")
            .map(|object| object.to_string())
    };

    assert_eq!(read("refs/tags/v1"), Some(tag));
    assert_eq!(
        read("refs/heads/main"),
        Some(head_of(repository.path()).to_string())
    );
}

#[test]
fn a_packed_ref_and_a_symbolic_ref_are_read_as_git_reads_them() {
    let cloned = a_repository_cloned_from_a_bare_origin(&mut seeding::seeding!());
    git(cloned.path(), &["pack-refs", "--all"]);

    let read = opened_at(cloned.path())
        .reference(&reference("refs/remotes/origin/HEAD"))
        .expect("the store reads");

    assert_eq!(
        read.map(|object| object.to_string()),
        Some(head_of(cloned.path()).to_string())
    );
}

const NAMED_FOR_WINDOWS_DEVICES: [&str; 3] =
    ["refs/heads/aux", "refs/heads/con.x", "refs/heads/feat/nul"];

fn packed(repository: &Path, names: &[&str], object: &Commit) {
    let packed: String = names
        .iter()
        .map(|name| format!("{object} {name}\n"))
        .collect();
    std::fs::write(
        repository.join(".git/packed-refs"),
        format!("# pack-refs with: peeled fully-peeled sorted \n{packed}"),
    )
    .expect("the packed refs are written");
}

#[test]
fn a_packed_ref_named_for_a_windows_device_is_read() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let head = head_of(repository.path());
    packed(repository.path(), &NAMED_FOR_WINDOWS_DEVICES, &head);
    let opened = opened_at(repository.path());

    for name in NAMED_FOR_WINDOWS_DEVICES {
        let read = opened.reference(&reference(name)).expect("the store reads");
        assert_eq!(
            read.map(|object| object.to_string()),
            Some(head.to_string()),
            "{name}"
        );
    }
    assert_eq!(
        opened.resolve(&branch("aux")).expect("the store reads"),
        Some(head)
    );
}

#[test]
fn a_symbolic_ref_to_a_packed_ref_named_for_a_windows_device_is_followed() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let head = head_of(repository.path());
    packed(repository.path(), &NAMED_FOR_WINDOWS_DEVICES, &head);
    git(
        repository.path(),
        &["symbolic-ref", "refs/keep/device", "refs/heads/aux"],
    );

    assert_eq!(
        resolved(
            repository.path(),
            &Revision::Ref(reference("refs/keep/device"))
        ),
        Some(head)
    );
}

#[test]
fn an_absent_ref_named_for_a_windows_device_answers_none() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    git(
        repository.path(),
        &["symbolic-ref", "refs/keep/device", "refs/heads/aux"],
    );
    let opened = opened_at(repository.path());

    for name in NAMED_FOR_WINDOWS_DEVICES
        .into_iter()
        .chain(["refs/keep/device"])
    {
        let read = opened.reference(&reference(name)).expect("the store reads");
        assert_eq!(read, None, "{name}");
    }
}

#[cfg(windows)]
#[test]
fn a_loose_file_named_for_a_windows_device_is_never_opened() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let at = repository.path();
    git(at, &["config", "gitoxide.core.protectWindows", "false"]);
    git(
        at,
        &["symbolic-ref", "refs/keep/device", "refs/heads/con.x"],
    );
    let head = head_of(at);
    let beneath = at.canonicalize().expect("the repository's full path");
    std::fs::write(beneath.join(".git/refs/heads/con.x"), format!("{head}\n"))
        .expect("a verbatim path takes a device's name");
    let opened = opened_at(at);

    for name in ["refs/heads/con.x", "refs/keep/device"] {
        let read = opened.reference(&reference(name)).expect("the store reads");
        assert_eq!(read, None, "{name}");
    }
}

#[test]
fn an_absent_ref_answers_none() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    assert_eq!(
        opened_at(repository.path())
            .reference(&reference("refs/heads/gone"))
            .expect("the store reads"),
        None
    );
}

#[test]
fn the_merge_base_of_two_branches_is_where_they_parted() {
    let mut seeding = seeding::seeding!();
    let (repository, first, second) = two_commits(&mut seeding);
    git(
        repository.path(),
        &["switch", "--quiet", "--create", "side", first.as_str()],
    );
    let aside = a_commit(&mut seeding).made_in(repository.path());

    assert_eq!(
        opened_at(repository.path())
            .merge_base(&second, &aside)
            .expect("the store reads"),
        Some(first)
    );
}

#[test]
fn the_merge_base_of_a_commit_and_its_ancestor_is_the_ancestor() {
    let (repository, first, second) = two_commits(&mut seeding::seeding!());
    let opened = opened_at(repository.path());

    for [of, and] in [[&second, &first], [&first, &second]] {
        assert_eq!(
            opened.merge_base(of, and).expect("the store reads"),
            Some(first.clone())
        );
    }
}

#[track_caller]
fn a_history_of(repository: &Path, commits: &[(u32, &[usize])]) -> Vec<Commit> {
    let name = |at: usize| format!("refs/heads/commit-{at}");
    let mut stream = String::new();
    for (at, (seconds, parents)) in commits.iter().enumerate() {
        let title = name(at);
        stream += &format!(
            "commit {title}\ncommitter Ada <ada@example.com> {} +0000\ndata {}\n{title}\n",
            1_000_000_000 + seconds,
            title.len(),
        );
        for (order, parent) in parents.iter().enumerate() {
            let joined = if order == 0 { "from" } else { "merge" };
            stream += &format!("{joined} {}\n", name(*parent));
        }
    }
    ask_feeding(
        git_command()
            .arg("-C")
            .arg(repository)
            .args(["fast-import", "--quiet"]),
        stream.as_bytes(),
    )
    .expect("git is on PATH")
    .required()
    .expect("git imports the history");
    let names: Vec<String> = (0..commits.len()).map(name).collect();
    let mut asked = vec!["rev-parse"];
    asked.extend(names.iter().map(String::as_str));
    git(repository, &asked).lines().map(commit).collect()
}

#[track_caller]
fn merge_base_as_git_prints_it(repository: &Path, of: &Commit, and: &Commit) -> Commit {
    let read = opened_at(repository)
        .merge_base(of, and)
        .expect("the store reads")
        .expect("the two share history");
    let printed = git(repository, &["merge-base", of.as_str(), and.as_str()]);
    assert_eq!(read, commit(&printed));
    read
}

const LONG_LINE: usize = 3;
const SHORT_LINE: usize = 4;

#[track_caller]
fn a_criss_cross_merge(repository: &Path, long_line_at: u32, short_line_at: u32) -> Vec<Commit> {
    a_history_of(
        repository,
        &[
            (0, &[]),
            (1, &[0]),
            (2, &[1]),
            (long_line_at, &[2]),
            (short_line_at, &[0]),
            (1_000, &[LONG_LINE, SHORT_LINE]),
            (1_000, &[SHORT_LINE, LONG_LINE]),
        ],
    )
}

#[test]
fn of_several_merge_bases_the_one_committed_last_is_answered() {
    let repository = a_repository(&mut seeding::seeding!());
    let commits = a_criss_cross_merge(repository.path(), 3, 900);

    assert_eq!(
        merge_base_as_git_prints_it(repository.path(), &commits[5], &commits[6]),
        commits[SHORT_LINE]
    );
}

#[test]
fn a_commit_graph_does_not_change_which_of_several_merge_bases_is_answered() {
    let repository = a_repository(&mut seeding::seeding!());
    let commits = a_criss_cross_merge(repository.path(), 3, 900);
    git(repository.path(), &["commit-graph", "write", "--reachable"]);

    assert_eq!(
        merge_base_as_git_prints_it(repository.path(), &commits[5], &commits[6]),
        commits[SHORT_LINE]
    );
}

#[test]
fn merge_bases_committed_at_one_moment_are_told_apart_by_the_commit_asked_about_first() {
    let repository = a_repository(&mut seeding::seeding!());
    let commits = a_criss_cross_merge(repository.path(), 900, 900);
    git(repository.path(), &["commit-graph", "write", "--reachable"]);

    for (of, and, base) in [(5, 6, LONG_LINE), (6, 5, SHORT_LINE)] {
        assert_eq!(
            merge_base_as_git_prints_it(repository.path(), &commits[of], &commits[and]),
            commits[base]
        );
    }
}

#[test]
fn an_ancestor_of_the_merge_base_is_not_answered_for_being_dated_later() {
    let repository = a_repository(&mut seeding::seeding!());
    let commits = a_history_of(
        repository.path(),
        &[
            (6, &[]),
            (4, &[0]),
            (6, &[0, 1]),
            (2, &[0]),
            (4, &[2]),
            (1, &[3, 2]),
            (2, &[5, 1]),
            (2, &[2, 5]),
        ],
    );

    assert_eq!(
        merge_base_as_git_prints_it(repository.path(), &commits[6], &commits[7]),
        commits[5]
    );
}

#[test]
fn a_commit_missing_on_the_way_to_the_merge_base_is_unreadable_rather_than_none() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    let at = repository.path();
    let root = head_of(at);
    let missing = a_commit(&mut seeding).made_in(at);
    let beyond = a_commit(&mut seeding).made_in(at);
    git(
        at,
        &["switch", "--quiet", "--create", "side", root.as_str()],
    );
    let aside = a_commit(&mut seeding).made_in(at);
    forgotten(at, &missing);

    let refused = opened_at(at)
        .merge_base(&beyond, &aside)
        .expect_err("the history is broken");

    let Unreadable::MergeBase {
        fault: MergeBaseFault::Store(_),
        ..
    } = &refused
    else {
        panic!("expected the store to refuse, got {refused:?}");
    };
}

#[test]
fn histories_cut_before_they_meet_have_no_merge_base() {
    let mut seeding = seeding::seeding!();
    let origin = a_committed_repository(&mut seeding);
    git(origin.path(), &["switch", "--quiet", "--create", "side"]);
    let aside = a_commit(&mut seeding).made_in(origin.path());
    git(origin.path(), &["switch", "--quiet", DEFAULT_BRANCH]);
    let main = a_commit(&mut seeding).made_in(origin.path());
    let shallow = TempDir::new().expect("a directory for the clone");
    git(
        shallow.path(),
        &[
            "clone",
            "--quiet",
            "--depth=1",
            "--no-single-branch",
            &file_url_of(origin.path()),
            ".",
        ],
    );

    assert_eq!(
        opened_at(shallow.path())
            .merge_base(&main, &aside)
            .expect("the store reads"),
        None
    );
}

#[test]
fn unrelated_histories_have_no_merge_base() {
    let mut seeding = seeding::seeding!();
    let repository = a_committed_repository(&mut seeding);
    let main = head_of(repository.path());
    git(
        repository.path(),
        &["switch", "--quiet", "--orphan", "unrelated"],
    );
    let unrelated = a_commit(&mut seeding).made_in(repository.path());

    assert_eq!(
        opened_at(repository.path())
            .merge_base(&main, &unrelated)
            .expect("the store reads"),
        None
    );
}

#[test]
fn a_commit_the_repository_does_not_hold_has_no_tree() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    let opened = opened_at(repository.path());
    let tree = opened.tree(&commit(NOWHERE)).expect("the store reads");

    assert!(tree.is_none(), "{tree:?}");
}

#[test]
fn a_commit_the_repository_does_not_hold_has_no_merge_base() {
    let repository = a_committed_repository(&mut seeding::seeding!());

    let base = opened_at(repository.path())
        .merge_base(&head_of(repository.path()), &commit(NOWHERE))
        .expect("the store reads");

    assert_eq!(base, None);
}

#[test]
fn a_repository_moves_to_the_thread_that_reads_it() {
    let repository = a_committed_repository(&mut seeding::seeding!());
    let opened = opened_at(repository.path());

    let read = std::thread::spawn(move || opened.resolve(&Revision::Head))
        .join()
        .expect("the reading thread finishes")
        .expect("the store reads");

    assert_eq!(read, Some(head_of(repository.path())));
}

#[test]
fn a_remote_answers_its_url_as_written() {
    let repository = a_repository(&mut seeding::seeding!());
    for (key, value) in [
        ("remote.origin.url", "short:notes.git"),
        ("url.https://example.invalid/.insteadOf", "short:"),
    ] {
        git(repository.path(), &["config", key, value]);
    }

    assert_eq!(
        opened_at(repository.path())
            .remote_url(&RemoteName::origin())
            .expect("the configuration reads"),
        Some("short:notes.git".to_owned())
    );
}

#[test]
fn a_repository_without_a_remote_has_no_url_for_it() {
    let repository = a_repository(&mut seeding::seeding!());

    assert_eq!(
        opened_at(repository.path())
            .remote_url(&RemoteName::origin())
            .expect("the configuration reads"),
        None
    );
}

#[test]
fn a_repository_whose_configuration_does_not_parse_is_unreadable() {
    let repository = a_repository(&mut seeding::seeding!());
    std::fs::write(
        repository.path().join(".git/config"),
        "[remote \"origin\"\n",
    )
    .expect("the configuration is writable");

    let refused = Repository::open(repository.path()).expect_err("the configuration is refused");

    let Unreadable::Repository {
        fault: RepositoryFault::Store(_),
        ..
    } = refused
    else {
        panic!("expected the configuration to be refused, got {refused:?}");
    };
}

#[test]
fn a_repository_nested_in_another_answers_for_itself() {
    let mut seeding = seeding::seeding!();
    let outer = a_committed_repository(&mut seeding);
    let nested = outer.path().join(a_file_name(&mut seeding));
    initialised(&mut seeding, &nested);
    let inner = a_commit(&mut seeding).made_in(&nested);

    assert_eq!(resolved(&nested, &Revision::Head), Some(inner));
}
