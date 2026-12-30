use {
    dotfiles_configurator::machine::local::clone,
    git_seeding::{a_commit, a_repository, file_url_of, git, head_of},
    std::{
        fs,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
};

const LONGEST_PATH_LIBGIT2_TAKES: usize = 4096;
const TRACKED: &str = "tracked.txt";

#[test]
fn a_fresh_clone_lands_on_the_branch_its_origin_has_checked_out_and_tracks_it() {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(origin.path());
    git(
        origin.path(),
        &["switch", "--quiet", "--create", "development"],
    );
    a_commit(&mut seeding)
        .holding(TRACKED, "as development has it")
        .made_in(origin.path());
    let directory = tempfile::tempdir().expect("a directory for the clone");

    clone::make(
        &file_url_of(origin.path()),
        directory.path(),
        git2::FetchOptions::new(),
    )
    .expect("the origin can be cloned");

    assert_eq!(head_of(directory.path()), head_of(origin.path()));
    assert_eq!(
        git(
            directory.path(),
            &["rev-parse", "--abbrev-ref", "HEAD", "HEAD@{upstream}"]
        ),
        "development\norigin/development"
    );
    assert_eq!(
        fs::read_to_string(directory.path().join(TRACKED)).expect("the clone holds the file"),
        "as development has it"
    );
}

fn an_origin() -> TempDir {
    let mut seeding = seeding::seeding!();
    let origin = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(origin.path());
    origin
}

fn fails_to_clone(url: &str, directory: &Path) {
    clone::make(url, directory, git2::FetchOptions::new()).expect_err("the clone fails");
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
    let beside = tempfile::tempdir().expect("a directory for the clone");
    let directory = beside.path().join("clone");

    fails_to_clone(&url_of_no_repository(&beside), &directory);

    assert!(!directory.exists());
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_no_folder_where_there_was_none() {
    let origin = an_origin();
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = a_directory_too_deep_for_a_repository_inside(&root);
    fs::create_dir_all(directory.parent().expect("a parent")).expect("the parent can be made");

    fails_to_clone(&file_url_of(origin.path()), &directory);

    assert!(!directory.exists());
}

#[test]
fn a_clone_whose_repository_cannot_be_created_leaves_an_empty_folder_that_was_there_empty() {
    let origin = an_origin();
    let root = tempfile::tempdir().expect("a directory for the clone");
    let directory = a_directory_too_deep_for_a_repository_inside(&root);
    fs::create_dir_all(&directory).expect("the directory can be made");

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
