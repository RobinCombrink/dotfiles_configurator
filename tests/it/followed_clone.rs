use {
    dotfiles_configurator::{
        configuration::{CloneDepth, GitCommit, GitReferenceName},
        machine::{
            HeldReason, Placement,
            clone_reading::{BranchDrift, CheckedOut, CloneHold, CloneReadFailure},
            local::clone,
        },
    },
    git_seeding::{
        ClonedRepository, a_commit, a_repository_cloned_from_a_bare_origin, file_url_of, git,
        head_of,
    },
    seeding::Seeding,
    std::{fs, num::NonZeroU32, path::Path},
    tempfile::TempDir,
};

const STABLE: &str = "stable";
const TRACKED: &str = "tracked.txt";
const ONLY_ON_STABLE: &str = "only-on-stable.txt";
const UNCHANGED_BY_CORE_AUTOCRLF: &str = "* -text\n.gitattributes text\n";

fn stable() -> GitReferenceName {
    GitReferenceName::from(STABLE)
}

fn one_commit() -> CloneDepth {
    CloneDepth::from(NonZeroU32::MIN)
}

fn commit_named(directory: &Path, revision: &str) -> GitCommit {
    GitCommit::try_from(git(directory, &["rev-parse", revision]).as_str())
        .expect("git names a full commit")
}

struct Upstream {
    seeding: Seeding,
    authored: ClonedRepository,
}

impl Upstream {
    fn new(mut seeding: Seeding) -> Self {
        let authored = a_repository_cloned_from_a_bare_origin(&mut seeding);
        a_commit(&mut seeding)
            .holding(".gitattributes", UNCHANGED_BY_CORE_AUTOCRLF)
            .made_in(authored.path());
        a_commit(&mut seeding)
            .holding(TRACKED, "as main has it\n")
            .made_in(authored.path());
        git(authored.path(), &["push", "--quiet", "origin", "main"]);
        git(authored.path(), &["switch", "--quiet", "--create", STABLE]);
        a_commit(&mut seeding)
            .holding(ONLY_ON_STABLE, "as stable has it\n")
            .made_in(authored.path());
        git(authored.path(), &["push", "--quiet", "origin", STABLE]);
        Self { seeding, authored }
    }

    fn tip(&self) -> GitCommit {
        commit_named(self.authored.origin(), STABLE)
    }

    fn moves_stable(&mut self) -> GitCommit {
        a_commit(&mut self.seeding).made_in(self.authored.path());
        git(self.authored.path(), &["push", "--quiet", "origin", STABLE]);
        self.tip()
    }

    fn rewrites_stable(&mut self) -> GitCommit {
        a_commit(&mut self.seeding)
            .amending()
            .made_in(self.authored.path());
        git(
            self.authored.path(),
            &["push", "--quiet", "--force", "origin", STABLE],
        );
        self.tip()
    }

    fn cloned(&self, options: &[&str]) -> Clone {
        let directory = tempfile::tempdir().expect("a directory for the clone");
        let url = file_url_of(self.authored.origin());
        let arguments: Vec<&str> = ["clone", "--quiet"]
            .into_iter()
            .chain(options.iter().copied())
            .chain([url.as_str(), "."])
            .collect();
        git(directory.path(), &arguments);
        git(directory.path(), &["config", "user.name", "Alice"]);
        git(
            directory.path(),
            &["config", "user.email", "alice@example.invalid"],
        );
        git(directory.path(), &["config", "commit.gpgsign", "false"]);
        Clone { directory }
    }
}

struct Clone {
    directory: TempDir,
}

#[derive(Debug, PartialEq, Eq)]
struct Standing {
    head: String,
    branches: String,
    status: String,
}

impl Clone {
    fn path(&self) -> &Path {
        self.directory.path()
    }

    fn commit(&self) -> GitCommit {
        commit_named(self.path(), "HEAD")
    }

    fn write(&self, file: &str, contents: &str) {
        fs::write(self.path().join(file), contents).expect("the clone is writable");
    }

    fn holds(&self, file: &str) -> String {
        fs::read_to_string(self.path().join(file)).expect("the clone holds the file")
    }

    fn standing(&self) -> Standing {
        Standing {
            head: fs::read_to_string(self.path().join(".git").join("HEAD")).expect("a HEAD"),
            branches: git(
                self.path(),
                &[
                    "for-each-ref",
                    "refs/heads",
                    "--format=%(refname) %(objectname)",
                ],
            ),
            status: git(self.path(), &["status", "--porcelain"]),
        }
    }

    fn drift(&self) -> Result<Option<BranchDrift>, CloneReadFailure> {
        clone::read_head(self.path(), &stable(), git2::RemoteCallbacks::new())
            .map(|reading| reading.drift_from(&stable()))
    }

    fn follow(&self, depth: Option<CloneDepth>) -> Placement {
        clone::follow(self.path(), &stable(), depth, |refspec, depth| {
            let deep_as = depth.map(|depth| format!("--depth={depth}"));
            let arguments: Vec<&str> = ["fetch", "--quiet"]
                .into_iter()
                .chain(deep_as.as_deref())
                .chain(["origin", refspec])
                .collect();
            git(self.path(), &arguments);
            Ok(())
        })
        .expect("the clone can be followed")
    }

    fn assert_follows(&self, tip: &GitCommit) {
        assert_eq!(
            git(self.path(), &["symbolic-ref", "HEAD"]),
            "refs/heads/stable"
        );
        assert_eq!(&self.commit(), tip);
        assert_eq!(git(self.path(), &["status", "--porcelain"]), "");
    }

    fn assert_tracks_stable(&self) {
        assert_eq!(
            git(
                self.path(),
                &["rev-parse", "--symbolic-full-name", "stable@{upstream}"]
            ),
            "refs/remotes/origin/stable"
        );
    }

    fn assert_held_untouched(&self, depth: Option<CloneDepth>, expected: CloneHold) {
        let before = self.standing();

        let placement = self.follow(depth);

        assert_eq!(placement, Placement::Held(HeldReason::Clone(expected)));
        assert_eq!(self.standing(), before);
    }
}

#[test]
fn a_clone_on_another_branch_has_drifted_naming_the_branch_it_is_on() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);

    assert_eq!(
        clone.drift().unwrap(),
        Some(BranchDrift::NotCheckedOut {
            declared: stable(),
            checked_out: CheckedOut::Branch(GitReferenceName::from("main")),
        })
    );
}

#[test]
fn a_clone_with_no_branch_checked_out_has_drifted_even_at_the_tip() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    git(
        clone.path(),
        &["checkout", "--quiet", "--detach", "origin/stable"],
    );

    assert_eq!(
        clone.drift().unwrap(),
        Some(BranchDrift::NotCheckedOut {
            declared: stable(),
            checked_out: CheckedOut::NoBranch,
        })
    );
}

#[test]
fn a_clone_on_the_branch_at_its_tip_has_not_drifted() {
    let upstream = Upstream::new(seeding::seeding!());

    assert_eq!(
        upstream.cloned(&["--branch", STABLE]).drift().unwrap(),
        None
    );
}

#[test]
fn a_clone_whose_branch_has_moved_on_origin_has_drifted_naming_both_commits() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    let commit = clone.commit();
    let tip = upstream.moves_stable();

    assert_eq!(
        clone.drift().unwrap(),
        Some(BranchDrift::WithoutTheTip {
            branch: stable(),
            commit,
            tip,
        })
    );
}

#[test]
fn a_clone_holding_a_commit_beyond_the_tip_has_not_drifted() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    a_commit(&mut upstream.seeding).made_in(clone.path());

    assert_eq!(clone.drift().unwrap(), None);
}

#[test]
fn a_shallow_clone_holding_a_commit_beyond_the_tip_has_not_drifted() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--depth", "1", "--branch", STABLE]);
    a_commit(&mut upstream.seeding).made_in(clone.path());

    assert_eq!(clone.drift().unwrap(), None);
}

#[test]
fn reading_the_tip_of_a_branch_that_moved_leaves_every_reference_and_file_as_it_was() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    upstream.moves_stable();
    let references = || {
        git(
            clone.path(),
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        )
    };
    let (standing, before) = (clone.standing(), references());

    clone.drift().unwrap();

    assert_eq!(references(), before);
    assert_eq!(clone.standing(), standing);
    assert!(!clone.path().join(".git").join("FETCH_HEAD").exists());
}

#[test]
fn a_branch_origin_does_not_hold_cannot_be_read_naming_it() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);

    let failure = clone::read_head(
        clone.path(),
        &GitReferenceName::from("no-such-branch"),
        git2::RemoteCallbacks::new(),
    )
    .unwrap_err();

    let CloneReadFailure::OriginHoldsNoBranch { branch, .. } = failure else {
        panic!("{failure:?}");
    };
    assert_eq!(branch, GitReferenceName::from("no-such-branch"));
}

#[test]
fn an_origin_that_does_not_answer_cannot_be_read() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    fs::rename(
        upstream.authored.origin(),
        upstream.authored.scratch().join("moved-away"),
    )
    .expect("the origin can be moved");

    let failure = clone.drift().unwrap_err();

    let CloneReadFailure::OriginUnlisted { .. } = failure else {
        panic!("{failure:?}");
    };
}

#[test]
fn a_clean_clone_on_another_branch_is_switched_to_the_tip_and_tracks_it() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&upstream.tip());
    clone.assert_tracks_stable();
    assert_eq!(clone.holds(ONLY_ON_STABLE), "as stable has it\n");
}

#[test]
fn a_clone_behind_the_tip_is_fast_forwarded_to_it() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    let tip = upstream.moves_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_on_another_branch_whose_own_copy_of_the_branch_is_behind_reaches_the_tip() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    git(clone.path(), &["switch", "--quiet", "main"]);
    let tip = upstream.moves_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_single_branch_clone_is_switched_to_a_branch_it_had_never_fetched_and_tracks_it() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--single-branch", "--branch", "main"]);

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&upstream.tip());
    clone.assert_tracks_stable();
}

#[test]
fn a_shallow_clone_is_switched_holding_only_the_declared_depth_of_the_branch() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--depth", "1", "--branch", "main"]);

    assert_eq!(clone.follow(Some(one_commit())), Placement::Placed);

    clone.assert_follows(&upstream.tip());
    assert_eq!(
        git(clone.path(), &["rev-list", "--count", "HEAD"]),
        "1",
        "the branch was fetched beyond the depth declared"
    );
}

#[test]
fn a_shallow_clone_is_fast_forwarded_when_the_branch_moves() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--depth", "1", "--branch", STABLE]);
    upstream.moves_stable();
    let tip = upstream.moves_stable();

    assert_eq!(clone.follow(Some(one_commit())), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_with_a_changed_file_is_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    upstream.moves_stable();
    clone.write(TRACKED, "as Alice has it\n");

    clone.assert_held_untouched(None, CloneHold::UnfinishedWork(clone.path().to_path_buf()));
    assert_eq!(clone.holds(TRACKED), "as Alice has it\n");
}

#[test]
fn a_clone_with_a_staged_file_is_held() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    clone.write("new.txt", "as Alice has it\n");
    git(clone.path(), &["add", "new.txt"]);

    clone.assert_held_untouched(None, CloneHold::UnfinishedWork(clone.path().to_path_buf()));
}

#[test]
fn a_clone_in_the_middle_of_a_merge_is_held() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    fs::write(
        clone.path().join(".git").join("MERGE_HEAD"),
        format!("{}\n", upstream.tip()),
    )
    .expect("the clone is writable");

    clone.assert_held_untouched(None, CloneHold::UnfinishedWork(clone.path().to_path_buf()));
}

#[test]
fn an_untracked_file_is_kept_through_a_switch() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    clone.write("notes.txt", "as Alice has it\n");

    assert_eq!(clone.follow(None), Placement::Placed);

    assert_eq!(clone.commit(), upstream.tip());
    assert_eq!(clone.holds("notes.txt"), "as Alice has it\n");
}

#[test]
fn a_clone_with_an_untracked_file_where_the_branch_has_one_is_held() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    clone.write(ONLY_ON_STABLE, "as Alice has it\n");

    clone.assert_held_untouched(None, CloneHold::FilesInTheWay(clone.path().to_path_buf()));
    assert_eq!(clone.holds(ONLY_ON_STABLE), "as Alice has it\n");
}

#[test]
fn a_clone_with_an_ignored_file_where_the_branch_has_one_is_held() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    fs::create_dir_all(clone.path().join(".git").join("info")).expect("the clone is writable");
    clone.write(".git/info/exclude", &format!("{ONLY_ON_STABLE}\n"));
    clone.write(ONLY_ON_STABLE, "as Alice has it\n");

    clone.assert_held_untouched(None, CloneHold::FilesInTheWay(clone.path().to_path_buf()));
    assert_eq!(clone.holds(ONLY_ON_STABLE), "as Alice has it\n");
}

#[test]
fn a_clone_whose_branch_holds_a_commit_origin_moved_past_is_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    a_commit(&mut upstream.seeding).made_in(clone.path());
    upstream.moves_stable();

    clone.assert_held_untouched(
        None,
        CloneHold::CommitsOnlyInTheClone {
            branch: stable(),
            commit: clone.commit(),
        },
    );
}

#[test]
fn a_clone_on_another_branch_is_held_when_its_own_copy_of_the_branch_diverged() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    a_commit(&mut upstream.seeding).made_in(clone.path());
    let commit = clone.commit();
    git(clone.path(), &["switch", "--quiet", "main"]);
    upstream.moves_stable();

    clone.assert_held_untouched(
        None,
        CloneHold::CommitsOnlyInTheClone {
            branch: stable(),
            commit,
        },
    );
}

#[test]
fn a_clone_is_held_when_origin_rewrote_the_branch_and_nothing_else_holds_its_commits() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    upstream.rewrites_stable();

    clone.assert_held_untouched(
        None,
        CloneHold::CommitsOnlyInTheClone {
            branch: stable(),
            commit: clone.commit(),
        },
    );
}

#[test]
fn a_clone_is_moved_to_a_rewritten_branch_when_a_tag_holds_the_commits_left_behind() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let authored = upstream.authored.path();
    git(authored, &["tag", "3.47.9"]);
    git(authored, &["push", "--quiet", "origin", "3.47.9"]);
    let clone = upstream.cloned(&["--branch", STABLE]);
    let tip = upstream.rewrites_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_is_moved_to_a_rewritten_branch_when_a_remote_branch_holds_the_commits_left_behind() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let authored = upstream.authored.path();
    git(
        authored,
        &["push", "--quiet", "origin", "stable:refs/heads/release"],
    );
    let clone = upstream.cloned(&["--branch", STABLE]);
    let tip = upstream.rewrites_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_is_held_when_a_tag_holds_only_some_of_the_commits_left_behind() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let authored = upstream.authored.path();
    git(authored, &["tag", "3.47.9"]);
    git(authored, &["push", "--quiet", "origin", "3.47.9"]);
    let clone = upstream.cloned(&["--branch", STABLE]);
    a_commit(&mut upstream.seeding).made_in(clone.path());
    upstream.rewrites_stable();

    clone.assert_held_untouched(
        None,
        CloneHold::CommitsOnlyInTheClone {
            branch: stable(),
            commit: clone.commit(),
        },
    );
}

#[test]
fn commits_on_the_branch_switched_away_from_are_kept_on_it() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    a_commit(&mut upstream.seeding).made_in(clone.path());
    let kept = clone.commit();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&upstream.tip());
    assert_eq!(commit_named(clone.path(), "main"), kept);
}

#[test]
fn commits_beyond_the_tip_on_the_branch_switched_to_are_kept() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--branch", STABLE]);
    a_commit(&mut upstream.seeding).made_in(clone.path());
    let kept = clone.commit();
    git(clone.path(), &["switch", "--quiet", "main"]);

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&kept);
}

#[test]
fn a_clone_with_no_branch_checked_out_is_switched_where_a_branch_holds_its_commit() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    git(
        clone.path(),
        &["checkout", "--quiet", "--detach", "origin/main"],
    );

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&upstream.tip());
}

#[test]
fn a_clone_whose_commit_no_branch_holds_is_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&["--depth", "1", "--branch", "main"]);
    git(clone.path(), &["checkout", "--quiet", "--detach"]);
    a_commit(&mut upstream.seeding).made_in(clone.path());

    clone.assert_held_untouched(
        Some(one_commit()),
        CloneHold::CommitsOnNoBranch(clone.commit()),
    );
}

#[test]
fn a_clone_whose_branch_another_worktree_has_checked_out_is_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(&[]);
    let beside = tempfile::tempdir().expect("a directory for the worktree");
    let worktree = beside.path().join("worktree");
    git(
        clone.path(),
        &[
            "worktree",
            "add",
            "--quiet",
            &worktree.to_string_lossy(),
            STABLE,
        ],
    );
    upstream.moves_stable();

    clone.assert_held_untouched(None, CloneHold::CheckedOutInAnotherWorktree(stable()));
    assert_eq!(git(&worktree, &["status", "--porcelain"]), "");
}

#[test]
fn a_fresh_clone_lands_on_the_declared_branch_and_tracks_it() {
    let upstream = Upstream::new(seeding::seeding!());
    let directory = tempfile::tempdir().expect("a directory for the clone");
    let made = Clone { directory };

    clone::make(
        &file_url_of(upstream.authored.origin()),
        made.path(),
        Some(&stable()),
        git2::FetchOptions::new(),
    )
    .expect("the origin can be cloned");

    made.assert_follows(&upstream.tip());
    made.assert_tracks_stable();
}

#[test]
fn a_fresh_clone_declaring_no_branch_lands_on_the_one_origin_has_checked_out() {
    let upstream = Upstream::new(seeding::seeding!());
    let directory = tempfile::tempdir().expect("a directory for the clone");
    let made = Clone { directory };

    clone::make(
        &file_url_of(upstream.authored.origin()),
        made.path(),
        None,
        git2::FetchOptions::new(),
    )
    .expect("the origin can be cloned");

    assert_eq!(
        git(made.path(), &["symbolic-ref", "HEAD"]),
        "refs/heads/main"
    );
    assert_eq!(
        head_of(made.path()).to_string(),
        commit_named(upstream.authored.origin(), "main").to_string()
    );
}
