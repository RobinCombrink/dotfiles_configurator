use {
    dotfiles_configurator::{
        configuration::{CloneDepth, GitCommit, GitReferenceName},
        machine::{
            HeldReason, Placement,
            clone_reading::{CheckedOut, CloneHold, CloneReadFailure, HeadReading, OriginTip},
            local::clone,
        },
    },
    git_seeding::{a_commit, a_repository, file_url_of, git},
    seeding::Seeding,
    std::{
        fs,
        num::NonZeroU32,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
};

const MAIN: &str = "main";
const STABLE: &str = "stable";
const LONGEST_PATH_LIBGIT2_TAKES: usize = 4096;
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
    origin: TempDir,
}

impl Upstream {
    fn new(mut seeding: Seeding) -> Self {
        let origin = a_repository(&mut seeding);
        fs::write(
            origin.path().join(".gitattributes"),
            UNCHANGED_BY_CORE_AUTOCRLF,
        )
        .expect("the origin is writable");
        git(origin.path(), &["add", ".gitattributes"]);
        a_commit(&mut seeding)
            .holding(TRACKED, "as main has it\n")
            .made_in(origin.path());
        git(origin.path(), &["switch", "--quiet", "--create", STABLE]);
        a_commit(&mut seeding)
            .holding(ONLY_ON_STABLE, "as stable has it\n")
            .made_in(origin.path());
        Self { seeding, origin }
    }

    fn tip(&self) -> GitCommit {
        commit_named(self.origin.path(), STABLE)
    }

    fn moves_stable(&mut self) -> GitCommit {
        a_commit(&mut self.seeding).made_in(self.origin.path());
        self.tip()
    }

    fn rewrites_stable(&mut self) -> GitCommit {
        a_commit(&mut self.seeding)
            .amending()
            .made_in(self.origin.path());
        self.tip()
    }

    fn cloned(&self, branch: &str, options: &[&str]) -> Clone {
        let directory = tempfile::tempdir().expect("a directory for the clone");
        let url = file_url_of(self.origin.path());
        let arguments: Vec<&str> = [
            "clone",
            "--quiet",
            "--config",
            "user.name=Alice",
            "--config",
            "user.email=alice@example.invalid",
            "--config",
            "commit.gpgsign=false",
            "--branch",
            branch,
        ]
        .into_iter()
        .chain(options.iter().copied())
        .chain([url.as_str(), "."])
        .collect();
        git(directory.path(), &arguments);
        Clone { directory }
    }
}

struct Clone {
    directory: TempDir,
}

#[derive(Debug, PartialEq, Eq)]
struct Standing {
    head: String,
    references: String,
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

    fn standing(&self, references: &str) -> Standing {
        Standing {
            head: fs::read_to_string(self.path().join(".git").join("HEAD")).expect("a HEAD"),
            references: git(
                self.path(),
                &[
                    "for-each-ref",
                    references,
                    "--format=%(refname) %(objectname)",
                ],
            ),
            status: git(self.path(), &["status", "--porcelain"]),
        }
    }

    fn read_head(&self) -> Result<HeadReading, CloneReadFailure> {
        clone::read_head(self.path(), &stable(), git2::RemoteCallbacks::new())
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

    fn assert_held_untouched(&self, expected: CloneHold) {
        let before = self.standing("refs/heads");

        let placement = self.follow(None);

        assert_eq!(placement, Placement::Held(HeldReason::Clone(expected)));
        assert_eq!(self.standing("refs/heads"), before);
    }
}

#[test]
fn a_clone_on_a_branch_that_moved_on_origin_reads_the_tip_it_lacks() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(STABLE, &[]);
    let tip = upstream.moves_stable();

    assert_eq!(
        clone.read_head().unwrap(),
        HeadReading {
            checked_out: CheckedOut::Branch(stable()),
            commit: clone.commit(),
            tip: OriginTip::Missing(tip),
        }
    );
}

#[test]
fn a_clone_on_no_branch_with_a_commit_beyond_the_tip_reads_the_tip_as_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(STABLE, &["--depth", "1"]);
    git(clone.path(), &["checkout", "--quiet", "--detach"]);
    a_commit(&mut upstream.seeding).made_in(clone.path());

    assert_eq!(
        clone.read_head().unwrap(),
        HeadReading {
            checked_out: CheckedOut::NoBranch,
            commit: clone.commit(),
            tip: OriginTip::Held,
        }
    );
}

#[test]
fn reading_the_tip_of_a_branch_that_moved_leaves_every_reference_and_file_as_it_was() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(STABLE, &[]);
    upstream.moves_stable();
    let before = clone.standing("refs");

    clone.read_head().unwrap();

    assert_eq!(clone.standing("refs"), before);
    assert!(!clone.path().join(".git").join("FETCH_HEAD").exists());
}

#[test]
fn a_branch_origin_does_not_hold_cannot_be_read_naming_it() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &[]);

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
    let clone = upstream.cloned(STABLE, &[]);
    drop(upstream);

    let failure = clone.read_head().unwrap_err();

    let CloneReadFailure::OriginUnlisted { .. } = failure else {
        panic!("{failure:?}");
    };
}

#[test]
fn a_single_branch_clone_is_switched_to_a_branch_it_had_never_fetched_and_tracks_it() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &["--single-branch"]);

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&upstream.tip());
    clone.assert_tracks_stable();
}

#[test]
fn a_shallow_clone_is_switched_holding_only_the_declared_depth_of_the_branch() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &["--depth", "1"]);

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
    let clone = upstream.cloned(STABLE, &["--depth", "1"]);
    upstream.moves_stable();
    let tip = upstream.moves_stable();

    assert_eq!(clone.follow(Some(one_commit())), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_with_a_changed_file_is_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(STABLE, &[]);
    upstream.moves_stable();
    clone.write(TRACKED, "as Alice has it\n");

    clone.assert_held_untouched(CloneHold::UnfinishedWork(clone.path().to_path_buf()));
    assert_eq!(clone.holds(TRACKED), "as Alice has it\n");
}

#[test]
fn a_clone_in_the_middle_of_a_merge_is_held() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &[]);
    fs::write(
        clone.path().join(".git").join("MERGE_HEAD"),
        format!("{}\n", upstream.tip()),
    )
    .expect("the clone is writable");

    clone.assert_held_untouched(CloneHold::UnfinishedWork(clone.path().to_path_buf()));
}

#[test]
fn a_clone_with_an_ignored_file_where_the_branch_has_one_is_held() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &[]);
    fs::create_dir_all(clone.path().join(".git").join("info")).expect("the clone is writable");
    clone.write(".git/info/exclude", &format!("{ONLY_ON_STABLE}\n"));
    clone.write(ONLY_ON_STABLE, "as Alice has it\n");

    clone.assert_held_untouched(CloneHold::FilesInTheWay(clone.path().to_path_buf()));
    assert_eq!(clone.holds(ONLY_ON_STABLE), "as Alice has it\n");
}

#[test]
fn a_clone_is_moved_to_a_rewritten_branch_when_a_tag_holds_the_commits_left_behind() {
    let mut upstream = Upstream::new(seeding::seeding!());
    git(upstream.origin.path(), &["tag", "3.47.9"]);
    let clone = upstream.cloned(STABLE, &[]);
    let tip = upstream.rewrites_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_is_moved_to_a_rewritten_branch_when_a_remote_branch_holds_the_commits_left_behind() {
    let mut upstream = Upstream::new(seeding::seeding!());
    git(upstream.origin.path(), &["branch", "release", STABLE]);
    let clone = upstream.cloned(STABLE, &[]);
    let tip = upstream.rewrites_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_clone_is_held_when_a_tag_holds_only_some_of_the_commits_left_behind() {
    let mut upstream = Upstream::new(seeding::seeding!());
    git(upstream.origin.path(), &["tag", "3.47.9"]);
    let clone = upstream.cloned(STABLE, &[]);
    a_commit(&mut upstream.seeding).made_in(clone.path());
    upstream.rewrites_stable();

    clone.assert_held_untouched(CloneHold::CommitsOnlyInTheClone {
        branch: stable(),
        commit: clone.commit(),
    });
}

#[test]
fn a_clone_with_no_branch_checked_out_is_switched_where_a_branch_holds_its_commit() {
    let upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &[]);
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
    let clone = upstream.cloned(MAIN, &["--depth", "1"]);
    git(clone.path(), &["checkout", "--quiet", "--detach"]);
    a_commit(&mut upstream.seeding).made_in(clone.path());

    clone.assert_held_untouched(CloneHold::CommitsOnNoBranch(clone.commit()));
}

#[test]
fn a_clone_whose_branch_another_worktree_has_checked_out_is_held() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &[]);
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

    clone.assert_held_untouched(CloneHold::CheckedOutInAnotherWorktree(stable()));
    assert_eq!(git(&worktree, &["status", "--porcelain"]), "");
}

#[test]
fn a_clone_is_followed_when_the_worktree_that_had_its_branch_was_deleted() {
    let mut upstream = Upstream::new(seeding::seeding!());
    let clone = upstream.cloned(MAIN, &[]);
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
    drop(beside);
    let tip = upstream.moves_stable();

    assert_eq!(clone.follow(None), Placement::Placed);

    clone.assert_follows(&tip);
}

#[test]
fn a_fresh_clone_lands_on_the_declared_branch_and_tracks_it() {
    let upstream = Upstream::new(seeding::seeding!());
    git(upstream.origin.path(), &["switch", "--quiet", MAIN]);
    let directory = tempfile::tempdir().expect("a directory for the clone");
    let made = Clone { directory };

    clone::make(
        &file_url_of(upstream.origin.path()),
        made.path(),
        Some(&stable()),
        git2::FetchOptions::new(),
    )
    .expect("the origin can be cloned");

    made.assert_follows(&upstream.tip());
    made.assert_tracks_stable();
}

fn fails_to_clone(url: &str, directory: &Path) {
    clone::make(url, directory, None, git2::FetchOptions::new()).expect_err("the clone fails");
}

fn url_of_no_repository(beside: &TempDir) -> String {
    file_url_of(&beside.path().join("no-such-origin"))
}

fn a_directory_too_deep_for_a_repository_inside(root: &TempDir) -> PathBuf {
    // 2026-12-30: libgit2 1.9.1 on Windows expands each 8.3 short name in a path and copies the
    // result unchecked into a buffer of 4096 bytes, so a temp folder reached through one, such as
    // `C:\Users\RUNNER~1`, makes this path outgrow it and ends the process with 0xc0000409.
    let mut directory = dunce::canonicalize(root.path()).expect("the directory's full path");
    while directory.as_os_str().len() < LONGEST_PATH_LIBGIT2_TAKES - 210 {
        directory.push("d".repeat(200));
    }
    let left = LONGEST_PATH_LIBGIT2_TAKES - "/.git/".len() - directory.as_os_str().len();
    directory.join("d".repeat(left - 2))
}

#[test]
fn a_clone_that_fails_leaves_a_folder_that_was_there_with_its_files() {
    let upstream = Upstream::new(seeding::seeding!());
    let there_before = tempfile::tempdir().expect("a directory with files");
    let file = there_before.path().join("unpacked.txt");
    fs::write(&file, "as Alice has it\n").expect("the directory is writable");

    fails_to_clone(&file_url_of(upstream.origin.path()), there_before.path());

    assert_eq!(
        fs::read_to_string(&file).ok().as_deref(),
        Some("as Alice has it\n")
    );
    assert_eq!(entries_of(there_before.path()), ["unpacked.txt"]);
}

#[test]
fn a_clone_that_fails_leaves_an_empty_folder_that_was_there_empty() {
    let there_before = tempfile::tempdir().expect("an empty directory");

    fails_to_clone(&url_of_no_repository(&there_before), there_before.path());

    assert!(there_before.path().exists(), "the folder was removed");
    assert!(entries_of(there_before.path()).is_empty());
}

#[test]
fn a_clone_that_fails_leaves_no_folder_where_there_was_none() {
    let beside = tempfile::tempdir().expect("a directory for the clone");
    let directory = beside.path().join("clone");

    fails_to_clone(&url_of_no_repository(&beside), &directory);

    assert!(!directory.exists());
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_no_folder_where_there_was_none() {
    let upstream = Upstream::new(seeding::seeding!());
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = a_directory_too_deep_for_a_repository_inside(&root);
    fs::create_dir_all(directory.parent().expect("a parent")).expect("the parent can be made");

    fails_to_clone(&file_url_of(upstream.origin.path()), &directory);

    assert!(!directory.exists());
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_an_empty_folder_that_was_there_empty() {
    let upstream = Upstream::new(seeding::seeding!());
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = a_directory_too_deep_for_a_repository_inside(&root);
    fs::create_dir_all(&directory).expect("the directory can be made");

    fails_to_clone(&file_url_of(upstream.origin.path()), &directory);

    assert!(directory.exists(), "the folder was removed");
    assert!(entries_of(&directory).is_empty());
}

fn entries_of(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .expect("the directory is there")
        .map(|entry| {
            entry
                .expect("the entry can be read")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}
