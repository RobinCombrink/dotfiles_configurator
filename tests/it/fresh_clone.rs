use {
    crate::declarations::{assert_says_each_cause_once, no_credential, no_git_configuration},
    configuration::CloneDepth,
    dotfiles_configurator::machine::{
        gix_failure::GixFailure,
        local::{
            clone,
            git::{self, CloneFailure, CloneHistory, GitConfiguration, NewClone},
        },
    },
    git_seeding::{a_commit, a_repository, file_url_of, head_of},
    gix::{progress::Discard, remote::fetch::Shallow},
    std::{
        fs, io,
        num::NonZeroU32,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
};

const LONGEST_NAME: usize = 200;

const TRACKED: &str = "tracked.txt";

fn cloned(
    url: &str,
    directory: &Path,
    history: CloneHistory,
    configuration: &GitConfiguration,
) -> Result<(), CloneFailure> {
    git::clone(
        NewClone {
            url,
            directory,
            history,
        },
        configuration,
        &no_credential(),
        Discard,
    )
    .map_err(|failed| failed.failure)
}

fn asked(directory: &Path, arguments: &[&str]) -> String {
    git_seeding::git(directory, arguments)
}

fn an_origin_whose_development_is_checked_out() -> TempDir {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    for contents in ["first\n", "second\n", "third\n"] {
        a_commit(&mut seeding)
            .holding(TRACKED, contents)
            .made_in(origin.path());
    }
    asked(
        origin.path(),
        &["switch", "--quiet", "--create", "development"],
    );
    for contents in ["fourth\n", "fifth\n"] {
        a_commit(&mut seeding)
            .holding(TRACKED, contents)
            .made_in(origin.path());
    }
    origin
}

fn checked_out_and_tracked_in(directory: &Path) -> String {
    asked(
        directory,
        &["rev-parse", "--abbrev-ref", "HEAD", "HEAD@{upstream}"],
    )
}

#[test]
fn a_fresh_clone_holds_the_whole_history_at_the_branch_its_origin_has_checked_out() {
    let origin = an_origin_whose_development_is_checked_out();
    let home = tempfile::tempdir().expect("a home directory");
    let configuration = home.path().join(".gitconfig");
    fs::write(&configuration, "[core]\nautocrlf = true\n").expect("the home is writable");
    let directory = home.path().join("notes");

    cloned(
        &file_url_of(origin.path()),
        &directory,
        CloneHistory::Whole,
        &GitConfiguration::kept_in(home.path(), configuration),
    )
    .expect("the origin can be cloned");

    assert_eq!(head_of(&directory), head_of(origin.path()));
    assert_eq!(
        checked_out_and_tracked_in(&directory),
        "development\norigin/development"
    );
    assert_eq!(asked(&directory, &["rev-list", "--count", "HEAD"]), "5");
    assert!(!clone::is_shallow(&directory).expect("the clone can be read"));
    assert_eq!(
        fs::read_to_string(directory.join(TRACKED)).expect("the clone holds the file"),
        "fifth\r\n"
    );
    let own = fs::read_to_string(directory.join(".git").join("config")).expect("its configuration");
    assert!(!own.contains("autocrlf"), "{own}");
}

#[test]
fn a_repository_declaring_a_depth_is_cloned_with_every_branch_at_that_depth() {
    let origin = an_origin_whose_development_is_checked_out();
    let main = asked(origin.path(), &["rev-parse", "main"]);
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = root.path().join("personal").join("notes");

    cloned(
        &file_url_of(origin.path()),
        &directory,
        CloneHistory::Commits(CloneDepth::from(NonZeroU32::MIN)),
        &no_git_configuration(),
    )
    .expect("the origin can be cloned");

    assert_eq!(head_of(&directory), head_of(origin.path()));
    assert_eq!(
        checked_out_and_tracked_in(&directory),
        "development\norigin/development"
    );
    assert_eq!(asked(&directory, &["rev-parse", "origin/main"]), main);
    assert_eq!(asked(&directory, &["rev-list", "--count", "--all"]), "2");
    assert!(clone::is_shallow(&directory).expect("the clone can be read"));
    assert_eq!(asked(&directory, &["status", "--porcelain"]), "");
    assert_eq!(
        asked(&directory, &["config", "--get-all", "remote.origin.fetch"]),
        "+refs/heads/*:refs/remotes/origin/*"
    );
    assert_eq!(
        asked(&directory, &["config", "remote.origin.url"]),
        file_url_of(origin.path())
    );
}

#[test]
fn a_depth_past_the_deepest_git_counts_to_asks_for_the_whole_history() {
    let past_it = NonZeroU32::MAX;
    let deepest = NonZeroU32::new(i32::MAX.unsigned_abs()).expect("a depth");
    let just_short = NonZeroU32::new(deepest.get() - 1).expect("a depth");

    let asked_for = |depth| Shallow::from(CloneHistory::Commits(CloneDepth::from(depth)));

    assert_eq!(asked_for(past_it), Shallow::undo());
    assert_eq!(asked_for(just_short), Shallow::DepthAtRemote(just_short));
}

fn a_clone_of_no_origin_beneath(root: &Path) -> CloneFailure {
    cloned(
        &file_url_of(&root.join("no-such-origin")),
        &root.join("personal").join("notes"),
        CloneHistory::Whole,
        &no_git_configuration(),
    )
    .expect_err("there is no origin")
}

fn a_clone_beneath_a_file(file: &Path) -> CloneFailure {
    fs::write(file, "as Alice has it\n").expect("the directory is writable");

    cloned(
        "file:///no-such-origin",
        &file.join("notes"),
        CloneHistory::Whole,
        &no_git_configuration(),
    )
    .expect_err("a file is in the way")
}

#[test]
fn a_clone_that_fails_leaves_none_of_the_folders_it_made() {
    let root = tempfile::tempdir().expect("a directory for the clone");

    a_clone_of_no_origin_beneath(root.path());

    let left = fs::read_dir(root.path())
        .expect("the root is there")
        .count();
    assert_eq!(left, 0);
}

struct TooDeepForARepository {
    root: TempDir,
    directory: PathBuf,
}

impl TooDeepForARepository {
    fn made() -> Self {
        let root = tempfile::tempdir().expect("a directory for the clone");
        let mut directory = dunce::canonicalize(root.path()).expect("the directory's full path");
        while let Some(deeper) = (1..=LONGEST_NAME)
            .rev()
            .map(|length| directory.join("d".repeat(length)))
            .find(|deeper| fs::create_dir(deeper).is_ok() && holds_a_short_name(deeper))
        {
            directory = deeper;
        }
        assert!(
            fs::create_dir(directory.join(".git")).is_err(),
            "the directory leaves room for a repository"
        );
        Self { root, directory }
    }

    fn refuses_a_clone_of(&self, origin: &TempDir) {
        let failure = cloned(
            &file_url_of(origin.path()),
            &self.directory,
            CloneHistory::Whole,
            &no_git_configuration(),
        )
        .expect_err("the repository cannot be created");
        assert!(
            !matches!(failure, CloneFailure::FolderUncreated(_)),
            "{failure:?}"
        );
    }

    fn held(&self) -> usize {
        fs::read_dir(&self.directory)
            .expect("the directory can be read")
            .count()
    }
}

impl Drop for TooDeepForARepository {
    fn drop(&mut self) {
        let root = dunce::canonicalize(self.root.path()).expect("the directory's full path");
        for made in self.directory.ancestors().take_while(|made| *made != root) {
            let _ = fs::remove_dir(made);
        }
    }
}

fn holds_a_short_name(directory: &Path) -> bool {
    let within = directory.join("dd");
    let made = fs::create_dir(&within).is_ok();
    let removed = match made {
        true => fs::remove_dir(&within),
        false => fs::remove_dir(directory),
    };
    removed.expect("the directory can be removed");
    made
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_no_folder_where_there_was_none() {
    let origin = an_origin_whose_development_is_checked_out();
    let too_deep = TooDeepForARepository::made();
    fs::remove_dir(&too_deep.directory).expect("the directory can be removed");

    too_deep.refuses_a_clone_of(&origin);

    assert!(!too_deep.directory.exists());
    let above = too_deep.directory.parent().expect("a directory above it");
    assert!(above.exists(), "a folder that was there was removed");
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_an_empty_folder_that_was_there_empty() {
    let origin = an_origin_whose_development_is_checked_out();
    let too_deep = TooDeepForARepository::made();
    assert_eq!(too_deep.held(), 0);

    too_deep.refuses_a_clone_of(&origin);

    assert_eq!(too_deep.held(), 0);
}

#[test]
fn a_clone_whose_folder_cannot_be_made_leaves_what_is_in_the_way() {
    let root = tempfile::tempdir().expect("a directory for the clone");
    let in_the_way = root.path().join("alices.txt");

    let failure = a_clone_beneath_a_file(&in_the_way);

    assert!(
        matches!(failure, CloneFailure::FolderUncreated(_)),
        "{failure:?}"
    );
    assert_eq!(
        fs::read_to_string(&in_the_way).expect("the file"),
        "as Alice has it\n"
    );
}

#[test]
fn a_clone_that_fails_says_each_cause_once() {
    let denied = || io::Error::other("the disk said no");
    let root = tempfile::tempdir().expect("a directory for the clones");

    for failure in [
        a_clone_of_no_origin_beneath(root.path()),
        a_clone_beneath_a_file(&root.path().join("alices.txt")),
        CloneFailure::OriginUnwritten(denied()),
        CloneFailure::PartlyCheckedOut {
            unwritten: 2,
            path: TRACKED.to_owned(),
            error: GixFailure::from(gix::Error::from_error(denied())),
        },
    ] {
        assert_says_each_cause_once(&failure);
    }
}
