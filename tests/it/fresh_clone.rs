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

fn a_clone_of(origin: &TempDir, directory: &Path, history: CloneHistory) {
    git::clone(
        NewClone {
            url: &file_url_of(origin.path()),
            directory,
            history,
        },
        &no_git_configuration(),
        &no_credential(),
        Discard,
    )
    .expect("the origin can be cloned");
}

fn asked(directory: &Path, arguments: &[&str]) -> String {
    git_seeding::git(directory, arguments)
}

#[test]
fn a_fresh_clone_lands_on_the_branch_its_origin_has_checked_out_and_tracks_it() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(origin.path());
    asked(
        origin.path(),
        &["switch", "--quiet", "--create", "development"],
    );
    a_commit(&mut seeding)
        .holding(TRACKED, "as development has it")
        .made_in(origin.path());
    let directory = tempfile::tempdir().expect("a directory for the clone");

    a_clone_of(&origin, directory.path(), CloneHistory::Whole);

    assert_eq!(head_of(directory.path()), head_of(origin.path()));
    assert_eq!(
        asked(
            directory.path(),
            &["rev-parse", "--abbrev-ref", "HEAD", "HEAD@{upstream}"]
        ),
        "development\norigin/development"
    );
    assert_eq!(
        fs::read_to_string(directory.path().join(TRACKED)).expect("the clone holds the file"),
        "as development has it"
    );
    assert_eq!(asked(directory.path(), &["status", "--porcelain"]), "");
}

fn an_origin_of_three_commits() -> TempDir {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    for contents in ["first\n", "second\n", "third\n"] {
        a_commit(&mut seeding)
            .holding(TRACKED, contents)
            .made_in(origin.path());
    }
    origin
}

fn commits_read_in(directory: &Path) -> String {
    asked(directory, &["rev-list", "--count", "HEAD"])
}

#[test]
fn a_repository_declaring_a_depth_is_cloned_with_only_that_much_history() {
    let origin = an_origin_of_three_commits();
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = root.path().join("personal").join("notes");

    a_clone_of(
        &origin,
        &directory,
        CloneHistory::Commits(CloneDepth::from(NonZeroU32::MIN)),
    );

    assert_eq!(commits_read_in(&directory), "1");
    assert_eq!(head_of(&directory), head_of(origin.path()));
    assert!(clone::is_shallow(&directory).expect("the clone can be read"));
    assert_eq!(
        asked(
            &directory,
            &["rev-parse", "--abbrev-ref", "HEAD", "HEAD@{upstream}"]
        ),
        "main\norigin/main"
    );
    assert_eq!(
        fs::read_to_string(directory.join(TRACKED)).expect("the clone holds the file"),
        "third\n"
    );
    assert_eq!(
        asked(&directory, &["config", "remote.origin.url"]),
        file_url_of(origin.path())
    );
}

#[test]
fn a_repository_declaring_a_depth_is_cloned_with_every_branch_at_that_depth() {
    let mut seeding = seeding::seeding!();
    let origin = an_origin_of_three_commits();
    asked(origin.path(), &["switch", "--quiet", "--create", "feature"]);
    for contents in ["fourth\n", "fifth\n"] {
        a_commit(&mut seeding)
            .holding(TRACKED, contents)
            .made_in(origin.path());
    }
    let feature = head_of(origin.path()).to_string();
    asked(origin.path(), &["switch", "--quiet", "main"]);
    let directory = tempfile::tempdir().expect("a directory for the clone");

    a_clone_of(
        &origin,
        directory.path(),
        CloneHistory::Commits(CloneDepth::from(NonZeroU32::MIN)),
    );

    assert_eq!(
        asked(directory.path(), &["rev-parse", "origin/feature"]),
        feature
    );
    assert_eq!(
        asked(directory.path(), &["rev-list", "--count", "--all"]),
        "2"
    );
    assert_eq!(
        asked(
            directory.path(),
            &["config", "--get-all", "remote.origin.fetch"]
        ),
        "+refs/heads/*:refs/remotes/origin/*"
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

#[test]
fn a_repository_declaring_no_depth_is_cloned_with_its_whole_history() {
    let origin = an_origin_of_three_commits();
    let directory = tempfile::tempdir().expect("a directory for the clone");

    a_clone_of(&origin, directory.path(), CloneHistory::Whole);

    assert_eq!(commits_read_in(directory.path()), "3");
    assert!(!clone::is_shallow(directory.path()).expect("the clone can be read"));
}

fn cloned_under(origin: &TempDir, configuration: &str) -> TempDir {
    let home = tempfile::tempdir().expect("a home directory");
    let file = home.path().join(".gitconfig");
    fs::write(&file, configuration).expect("the home directory is writable");
    fs::write(home.path().join("windows.inc"), "[core]\nautocrlf = true\n")
        .expect("the home directory is writable");
    let clones = tempfile::tempdir().expect("a directory for the clone");

    git::clone(
        NewClone {
            url: &file_url_of(origin.path()),
            directory: &clones.path().join("notes"),
            history: CloneHistory::Whole,
        },
        &GitConfiguration::kept_in(home.path(), file),
        &no_credential(),
        Discard,
    )
    .expect("the origin can be cloned");
    clones
}

#[test]
fn a_clone_is_checked_out_with_the_line_endings_the_machines_git_configuration_sets() {
    let origin = an_origin_of_three_commits();
    for (configuration, checked_out) in [
        ("", "third\n"),
        ("[core]\nautocrlf = true\n", "third\r\n"),
        ("[core]\nautocrlf\n", "third\r\n"),
        ("[core]\nautocrlf = input\n", "third\n"),
        ("[include]\npath = ~/windows.inc\n", "third\r\n"),
        (
            "[includeIf \"gitdir:**/notes/.git\"]\npath = windows.inc\n",
            "third\r\n",
        ),
        (
            "[includeIf \"gitdir:**/elsewhere/.git\"]\npath = windows.inc\n",
            "third\n",
        ),
    ] {
        let clones = cloned_under(&origin, configuration);
        let clone = clones.path().join("notes");

        assert_eq!(
            fs::read_to_string(clone.join(TRACKED)).expect("the clone holds the file"),
            checked_out,
            "{configuration}"
        );
        let own = fs::read_to_string(clone.join(".git").join("config")).expect("its configuration");
        assert!(!own.contains("autocrlf"), "{own}");
    }
}

#[test]
fn a_file_git_is_told_to_normalise_takes_the_end_of_line_the_machine_sets() {
    let mut seeding = seeding::seeding!();
    let origin = an_origin_of_three_commits();
    a_commit(&mut seeding)
        .holding(".gitattributes", "*.txt text\n")
        .made_in(origin.path());

    for (configuration, checked_out) in [
        ("[core]\neol = crlf\n", "third\r\n"),
        ("[core]\neol = lf\n", "third\n"),
    ] {
        let clones = cloned_under(&origin, configuration);

        assert_eq!(
            fs::read_to_string(clones.path().join("notes").join(TRACKED))
                .expect("the clone holds the file"),
            checked_out,
            "{configuration}"
        );
    }
}

#[test]
fn nothing_else_the_machines_git_configuration_sets_reaches_a_clone() {
    let origin = an_origin_of_three_commits();
    let redirected = "[url \"file:///no/such/place/\"]\ninsteadOf = file://\n";

    let clones = cloned_under(&origin, &format!("[core]\nautocrlf = true\n{redirected}"));

    assert_eq!(commits_read_in(&clones.path().join("notes")), "3");
}

fn an_origin() -> TempDir {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(origin.path());
    origin
}

fn fails_to_clone(url: &str, directory: &Path) -> CloneFailure {
    git::clone(
        NewClone {
            url,
            directory,
            history: CloneHistory::Whole,
        },
        &no_git_configuration(),
        &no_credential(),
        Discard,
    )
    .expect_err("the clone fails")
}

#[test]
fn a_clone_that_fails_says_each_cause_once() {
    let root = tempfile::tempdir().expect("a directory for the clone");
    let in_the_way = root.path().join("alices.txt");
    fs::write(&in_the_way, "as Alice has it\n").expect("the directory is writable");
    let denied = || io::Error::other("the disk said no");

    for failure in [
        fails_to_clone(&url_of_no_repository(&root), &root.path().join("notes")),
        fails_to_clone(&url_of_no_repository(&root), &in_the_way.join("notes")),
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

fn url_of_no_repository(beside: &TempDir) -> String {
    file_url_of(&beside.path().join("no-such-origin"))
}

fn the_deepest_directory_that_can_be_made_beneath(root: &TempDir) -> PathBuf {
    let mut deepest = dunce::canonicalize(root.path()).expect("the directory's full path");
    while let Some(deeper) = (1..=LONGEST_NAME)
        .rev()
        .map(|length| deepest.join("d".repeat(length)))
        .find(|deeper| fs::create_dir(deeper).is_ok())
    {
        deepest = deeper;
    }
    deepest
}

#[test]
fn a_clone_that_fails_leaves_a_folder_that_was_there_with_its_files() {
    let origin = an_origin();
    let there_before = tempfile::tempdir().expect("a directory with files");
    let file = there_before.path().join("unpacked.txt");
    fs::write(&file, "as Alice has it\n").expect("the directory is writable");

    fails_to_clone(&file_url_of(origin.path()), there_before.path());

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
    let root = tempfile::tempdir().expect("a directory for the clone");
    let personal = root.path().join("personal");
    fs::create_dir(&personal).expect("the folder can be made");
    let file = personal.join("alices.txt");
    fs::write(&file, "as Alice has it\n").expect("the folder is writable");

    fails_to_clone(&url_of_no_repository(&root), &personal.join("notes"));

    assert_eq!(entries_of(&personal), ["alices.txt"]);
    assert_eq!(
        fs::read_to_string(&file).ok().as_deref(),
        Some("as Alice has it\n")
    );
}

#[test]
fn a_clone_that_fails_leaves_none_of_the_folders_it_made_above_its_own() {
    let root = tempfile::tempdir().expect("a directory for the clone");

    fails_to_clone(
        &url_of_no_repository(&root),
        &root.path().join("personal").join("notes"),
    );

    assert!(entries_of(root.path()).is_empty());
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_no_folder_where_there_was_none() {
    let origin = an_origin();
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = the_deepest_directory_that_can_be_made_beneath(&root);
    fs::remove_dir(&directory).expect("the directory can be removed");

    fails_to_clone(&file_url_of(origin.path()), &directory);

    assert!(!directory.exists());
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_an_empty_folder_that_was_there_empty() {
    let origin = an_origin();
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = the_deepest_directory_that_can_be_made_beneath(&root);

    fails_to_clone(&file_url_of(origin.path()), &directory);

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
