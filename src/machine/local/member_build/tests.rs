use {super::*, crate::reporting::RunKind, anyhow::anyhow};

fn afresh(because: &str) -> Preparation {
    Preparation::MakeAfresh {
        because: because.to_owned(),
    }
}

#[test]
fn a_worktree_is_moved_where_it_is_clean_and_made_where_there_is_none() {
    let prepared = [WorktreeStanding::Clean, WorktreeStanding::Absent]
        .map(|standing| preparation_of(standing).expect("it is prepared"));

    assert_eq!(prepared, [Preparation::Move, Preparation::Add]);
}

#[test]
fn only_a_worktree_of_no_such_clone_or_holding_changes_is_made_afresh() {
    let prepared = [
        WorktreeStanding::NotThisClones,
        WorktreeStanding::HoldingChanges(" M src/main.rs".to_owned()),
    ]
    .map(|standing| preparation_of(standing).expect("it is prepared"));

    assert_eq!(
        prepared,
        [
            afresh("it is not a worktree of this clone"),
            afresh("it holds changes nothing committed:  M src/main.rs"),
        ]
    );
}

struct Unreadable;

impl WorktreeStandings for Unreadable {
    fn standing_of(&self, _: &Path) -> WorktreeStanding {
        WorktreeStanding::Unread(anyhow!("its index is damaged"))
    }
}

#[test]
fn a_worktree_that_cannot_be_read_is_left_as_it_is_and_the_cause_is_named() {
    let scratch = tempfile::tempdir().expect("a directory");
    let report = RunReport::open_in(&scratch.path().join("logs"), RunKind::Apply).expect("a log");
    let revision = Commit::try_from("1".repeat(40)).expect("a full commit");
    let source = WorkspaceSource::of(scratch.path().join("clones").join("tools"), revision)
        .expect("a clone directory with a name");
    let build_cache = scratch.path().join("build-cache");
    let edit = source.directory(&build_cache).join("edit.rs");
    fs::create_dir_all(source.directory(&build_cache)).expect("a directory");
    fs::write(&edit, "an edit").expect("a file");

    let refusal =
        check_out(&source, &Unreadable, &build_cache, &report).expect_err("it cannot be read");

    assert_eq!(
        format!("{refusal:#}"),
        format!(
            "{} could not be read and is left as it is: its index is damaged",
            source.directory(&build_cache).display()
        )
    );
    assert_eq!(fs::read_to_string(edit).expect("the edit"), "an edit");
}
