use {super::*, crate::reporting::RunKind, git_seeding::a_committed_repository, tempfile::TempDir};

fn afresh(because: &str) -> Preparation {
    Preparation::MakeAfresh {
        because: because.to_owned(),
    }
}

#[test]
fn a_worktree_is_moved_where_it_is_clean_and_made_where_there_is_none() {
    let prepared = [WorktreeStanding::Clean, WorktreeStanding::Absent]
        .map(|standing| standing.preparation().expect("it is prepared"));

    assert_eq!(prepared, [Preparation::Move, Preparation::Add]);
}

#[test]
fn only_a_worktree_of_no_such_clone_or_holding_changes_is_made_afresh() {
    let prepared = [
        WorktreeStanding::NotThisClones,
        WorktreeStanding::HoldingChanges(" M src/main.rs".to_owned()),
    ]
    .map(|standing| standing.preparation().expect("it is prepared"));

    assert_eq!(
        prepared,
        [
            afresh("it is not a worktree of this clone"),
            afresh("it holds changes nothing committed:  M src/main.rs"),
        ]
    );
}

#[derive(Debug, PartialEq, thiserror::Error)]
#[error("its index is damaged")]
struct IndexDamaged;

struct Unreadable;

impl WorktreeStandings for Unreadable {
    fn standing_of(&self, _: &Path) -> WorktreeStanding {
        WorktreeStanding::Unread(IndexDamaged.into())
    }
}

fn a_report_within(scratch: &TempDir) -> RunReport {
    RunReport::open_in(&scratch.path().join("logs"), RunKind::Apply).expect("a log")
}

#[test]
fn a_worktree_that_cannot_be_read_is_refused_with_its_cause_and_left_as_it_is() {
    let scratch = tempfile::tempdir().expect("a directory");
    let report = a_report_within(&scratch);
    let revision = Commit::try_from("1".repeat(40)).expect("a full commit");
    let source = WorkspaceSource::of(scratch.path().join("clones").join("tools"), revision)
        .expect("a clone directory with a name");
    let build_cache = scratch.path().join("build-cache");
    let edit = source.directory(&build_cache).join("edit.rs");
    fs::create_dir_all(source.directory(&build_cache)).expect("a directory");
    fs::write(&edit, "an edit").expect("a file");

    let refusal =
        check_out(&source, &Unreadable, &build_cache, &report).expect_err("it cannot be read");

    assert_eq!(refusal.downcast_ref(), Some(&IndexDamaged));
    assert_eq!(fs::read_to_string(edit).expect("the edit"), "an edit");
}

struct CheckedOut {
    clone: TempDir,
    scratch: TempDir,
}

impl CheckedOut {
    fn beside_its_clone() -> Self {
        let checked_out = Self {
            clone: a_committed_repository(&mut seeding::seeding!()),
            scratch: tempfile::tempdir().expect("a directory"),
        };
        git_seeding::git(
            checked_out.clone.path(),
            &[
                "worktree",
                "add",
                "--quiet",
                "--detach",
                &checked_out.worktree().display().to_string(),
            ],
        );
        checked_out
    }

    fn worktree(&self) -> PathBuf {
        self.scratch.path().join("worktree")
    }

    fn standing(&self) -> WorktreeStanding {
        StandingsAskedOfGit {
            clone_directory: self.clone.path(),
            report: &a_report_within(&self.scratch),
        }
        .standing_of(&self.worktree())
    }

    #[track_caller]
    fn is_unread_naming(&self, damaged: &str) {
        let standing = self.standing();

        let WorktreeStanding::Unread(cause) = standing else {
            panic!("a damaged worktree read as {standing:?}");
        };
        assert!(format!("{cause:#}").contains(damaged), "{cause:#}");
    }
}

#[test]
fn a_worktree_nothing_changed_is_clean() {
    let standing = CheckedOut::beside_its_clone().standing();

    assert!(matches!(standing, WorktreeStanding::Clean), "{standing:?}");
}

#[test]
fn a_worktree_whose_index_is_damaged_is_unread_naming_the_index() {
    let checked_out = CheckedOut::beside_its_clone();
    let index = git_seeding::git(
        &checked_out.worktree(),
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    );

    fs::write(index, "no index").expect("a damaged index");

    checked_out.is_unread_naming("index");
}

#[test]
fn a_worktree_whose_git_file_is_damaged_is_unread_naming_the_file() {
    let checked_out = CheckedOut::beside_its_clone();
    let pointer = checked_out.worktree().join(".git");

    fs::write(&pointer, "no pointer").expect("a damaged .git");

    checked_out.is_unread_naming(&pointer.display().to_string());
}
