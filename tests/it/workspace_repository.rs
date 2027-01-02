use {
    crate::declarations::Reporting,
    cargo_workspace::Fingerprint,
    configuration::PackageName,
    dotfiles_configurator::{
        machine::{
            clone_reading::CloneReadFailure,
            local::{clone, workspace},
            workspace_reading::{TrackedWorkspace, WorkspaceReadFailure},
        },
        reporting::RunKind,
    },
    git_names::Commit,
    git_reading::{Presence, Unreadable},
    git_seeding::{a_commit, a_repository, file_url_of, git, head_of},
    seeding::Seeding,
    std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
};

const ABSENT: &str = "0123456789abcdef0123456789abcdef01234567";

fn absent() -> Commit {
    Commit::try_from(ABSENT).expect("a full commit")
}

fn written(top: &Path, relative: &str, contents: &str) {
    let path = top.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
    fs::write(path, contents).expect("a file");
}

fn committed(top: &Path) -> Commit {
    git(top, &["add", "--all"]);
    git(top, &["commit", "--quiet", "--message", "what it holds"]);
    head_of(top)
}

fn write_members(top: &Path, members: &[&str]) {
    let entries: String = members
        .iter()
        .map(|name| format!("\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n"))
        .collect();
    written(top, "Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n");
    written(top, "Cargo.lock", &format!("version = 4\n{entries}"));
    for name in members {
        written(
            top,
            &format!("tools/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        );
        written(top, &format!("tools/{name}/src/main.rs"), "fn main() {}\n");
    }
}

fn read(clone: &Path) -> Result<Option<TrackedWorkspace>, WorkspaceReadFailure> {
    workspace::read(
        clone,
        &clone.join("no-cargo-home"),
        Reporting::opening(RunKind::Plan).report(),
    )
}

fn read_at(
    clone: &Path,
    commit: &Commit,
) -> Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure> {
    workspace::read_at(
        clone,
        commit,
        &clone.join("no-cargo-home"),
        Reporting::opening(RunKind::Plan).report(),
    )
}

fn names<Held>(members: &BTreeMap<PackageName, Held>) -> Vec<&str> {
    members.keys().map(AsRef::as_ref).collect()
}

#[test]
fn a_clone_is_read_at_the_commit_its_branch_tracks_and_not_at_one_never_pushed() {
    let repository = a_repository(&mut seeding::seeding!());
    let top = repository.path();
    git(
        top,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/dotfiles.git",
        ],
    );
    write_members(top, &["alpha", "beta"]);
    let pushed = committed(top);
    git(top, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(
        top,
        &["branch", "--quiet", "--set-upstream-to", "origin/main"],
    );
    write_members(top, &["alpha", "beta", "gamma"]);
    committed(top);

    let reading = read(top).expect("it is read").expect("a clone");

    assert_eq!(reading.revision, pushed);
    assert_eq!(names(&reading.members), ["alpha", "beta"]);
}

#[test]
fn a_members_directory_is_the_one_its_workspace_lists_it_in_whatever_its_crate_is_named() {
    let repository = a_repository(&mut seeding::seeding!());
    let top = repository.path();
    write_members(top, &["alpha", "gamma"]);
    fs::rename(top.join("tools/gamma"), top.join("tools/third")).expect("it can be moved");
    let commit = committed(top);
    git(
        top,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/dotfiles.git",
        ],
    );
    git(top, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(
        top,
        &["branch", "--quiet", "--set-upstream-to", "origin/main"],
    );

    let reading = read(top).expect("it is read").expect("a clone");

    assert_eq!(reading.revision, commit);
    let directories: Vec<(&str, &Path)> = reading
        .members
        .iter()
        .map(|(name, member)| (name.as_ref(), member.reading.directory.as_path()))
        .collect();
    assert_eq!(
        directories,
        [
            ("alpha", Path::new("tools/alpha")),
            ("gamma", Path::new("tools/third")),
        ]
    );
}

#[test]
fn a_clone_is_read_at_any_commit_it_holds_and_says_why_it_reads_no_other() {
    let repository = a_repository(&mut seeding::seeding!());
    let top = repository.path();
    write_members(top, &["alpha"]);
    let older = committed(top);
    write_members(top, &["alpha", "beta"]);
    committed(top);
    let tree = git(top, &["rev-parse", "HEAD^{tree}"]);
    let naming_a_tree = Commit::try_from(tree.clone()).expect("a full id");

    let at_the_older = read_at(top, &older).expect("it is read");
    let refusals =
        [absent(), naming_a_tree].map(|id| read_at(top, &id).expect_err("no commit").to_string());

    assert_eq!(names(&at_the_older), ["alpha"]);
    assert_eq!(
        refusals,
        [
            format!("{ABSENT} is not in this clone"),
            format!("{tree} names a tree in this clone rather than a commit"),
        ]
    );
}

#[test]
fn a_clone_resolves_a_commit_it_holds_and_none_it_does_not() {
    let repository = a_repository(&mut seeding::seeding!());
    written(repository.path(), "README.md", "a commit\n");
    let held = committed(repository.path());

    let resolved = [&held, &absent()].map(|commit| {
        workspace::resolve_commit(repository.path(), commit).expect("the clone is read")
    });

    assert_eq!(resolved, [Presence::Present, Presence::Absent]);
}

struct MovedPin {
    repository: TempDir,
    cargo_home: TempDir,
    pins: [Commit; 2],
    commits: [Commit; 2],
}

impl MovedPin {
    fn between_equal_contents(seeding: &mut Seeding) -> Self {
        let shared = a_repository(seeding);
        written(
            shared.path(),
            "Cargo.toml",
            "[package]\nname = \"clock\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        git(shared.path(), &["add", "--all"]);
        let first = a_commit(seeding)
            .holding("src/lib.rs", "")
            .made_in(shared.path());
        let second = a_commit(seeding).empty().made_in(shared.path());
        let cargo_home = tempfile::tempdir().expect("a directory");
        let database = cargo_home.path().join("git").join("db").join("shared-0");
        fs::create_dir_all(&database).expect("a directory");
        git(
            &database,
            &[
                "clone",
                "--quiet",
                "--bare",
                &file_url_of(shared.path()),
                ".",
            ],
        );
        let repository = a_repository(seeding);
        let commits = [&first, &second].map(|pin| alpha_pinning_clock_at(repository.path(), pin));
        Self {
            repository,
            cargo_home,
            pins: [first, second],
            commits,
        }
    }

    fn database(&self) -> PathBuf {
        self.cargo_home
            .path()
            .join("git")
            .join("db")
            .join("shared-0")
    }

    fn compared_through(&self, cargo_home: &Path) -> PinComparison {
        let reporting = Reporting::opening(RunKind::Plan);
        let [before, after] = self.commits.each_ref().map(|commit| {
            workspace::read_at(
                self.repository.path(),
                commit,
                cargo_home,
                reporting.report(),
            )
            .expect("the workspace is read")
        });
        PinComparison {
            equal: before == after,
            faults: fs::read_to_string(reporting.report().log_path())
                .expect("a run log")
                .lines()
                .filter(|line| line.contains("could not be read"))
                .map(str::to_owned)
                .collect(),
        }
    }
}

struct PinComparison {
    equal: bool,
    faults: Vec<String>,
}

fn alpha_pinning_clock_at(top: &Path, pin: &Commit) -> Commit {
    let address = "https://example.invalid/shared";
    write_members(top, &["alpha"]);
    written(
        top,
        "tools/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nclock = { workspace = true }\n",
    );
    written(
        top,
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"tools/*\"]\n\n\
             [workspace.dependencies]\nclock = {{ git = \"{address}\", rev = \"{pin}\" }}\n"
        ),
    );
    written(
        top,
        "Cargo.lock",
        &format!(
            "version = 4\n\n\
             [[package]]\nname = \"alpha\"\nversion = \"0.1.0\"\ndependencies = [\"clock\"]\n\n\
             [[package]]\nname = \"clock\"\nversion = \"0.1.0\"\n\
             source = \"git+{address}?rev={pin}#{pin}\"\n"
        ),
    );
    committed(top)
}

#[test]
fn a_moved_pin_is_compared_by_what_cargo_fetched_and_by_its_commit_where_that_is_not_read() {
    let moved = MovedPin::between_equal_contents(&mut seeding::seeding!());
    let cargo_home = moved.cargo_home.path();

    let fetched = moved.compared_through(cargo_home);
    let never_fetched = moved.compared_through(&cargo_home.join("empty"));
    let database = moved.database();
    git(&database, &["config", "core.bare", "false"]);
    fs::rename(&database, cargo_home.join(".git")).expect("the database moves");
    fs::create_dir_all(&database).expect("a directory");
    let damaged_beneath_one_that_holds_the_pin = moved.compared_through(cargo_home);

    assert!(fetched.equal);
    assert!(!never_fetched.equal);
    assert!(!damaged_beneath_one_that_holds_the_pin.equal);
    assert_eq!(fetched.faults, Vec::<String>::new());
    assert_eq!(never_fetched.faults, Vec::<String>::new());
    let faults = damaged_beneath_one_that_holds_the_pin.faults;
    assert_eq!(faults.len(), 2, "{faults:?}");
    for (fault, pin) in faults.iter().zip(&moved.pins) {
        assert!(fault.contains(&pin.to_string()), "{fault}");
        assert!(fault.contains(&database.display().to_string()), "{fault}");
    }
}

#[test]
fn a_clone_cut_to_one_commit_is_shallow_and_the_one_it_was_cut_from_is_not() {
    let mut seeding = seeding::seeding!();
    let whole = a_repository(&mut seeding);
    for _ in 0..2 {
        a_commit(&mut seeding).made_in(whole.path());
    }
    let cut = tempfile::tempdir().expect("a directory");
    git(
        cut.path(),
        &[
            "clone",
            "--quiet",
            "--depth",
            "1",
            &file_url_of(whole.path()),
            ".",
        ],
    );

    let shallow = [&whole, &cut].map(|clone| clone::is_shallow(clone.path()).expect("it is read"));

    assert_eq!(shallow, [false, true]);
}

#[test]
fn a_clone_whose_git_directory_is_damaged_never_answers_from_the_repository_enclosing_it() {
    let enclosing = a_repository(&mut seeding::seeding!());
    write_members(enclosing.path(), &["alpha"]);
    let held = committed(enclosing.path());
    let damaged = enclosing.path().join("clones").join("damaged");
    fs::create_dir_all(damaged.join(".git")).expect("a directory");

    for refusal in [
        read(&damaged).expect_err("it is damaged"),
        read_at(&damaged, &held).expect_err("it is damaged"),
    ] {
        let WorkspaceReadFailure::CloneUnreadable { clone, .. } = refusal else {
            panic!("{refusal:?}");
        };
        assert_eq!(clone, damaged);
    }
    for refusal in [
        workspace::resolve_commit(&damaged, &held)
            .expect_err("it is damaged")
            .to_string(),
        clone::is_shallow(&damaged)
            .expect_err("it is damaged")
            .to_string(),
    ] {
        assert!(
            refusal.contains(&damaged.display().to_string()),
            "{refusal}"
        );
    }
}

#[test]
fn a_directory_holding_no_clone_yet_reports_no_workspace_rather_than_failing() {
    let directory = tempfile::tempdir().expect("a directory");

    assert_eq!(read(directory.path()).expect("nothing to fail"), None);
}

#[test]
fn a_directory_that_is_not_a_clone_cannot_be_asked_for_a_commit() {
    let directory = tempfile::tempdir().expect("a directory");

    let resolved = workspace::resolve_commit(directory.path(), &absent());

    assert!(
        matches!(
            &resolved,
            Err(Unreadable::Repository { holding, .. }) if holding == directory.path()
        ),
        "{resolved:?}"
    );
}

#[test]
fn a_directory_holding_no_clone_is_refused_naming_it_rather_than_read_as_whole() {
    let not_a_clone = tempfile::tempdir().expect("a directory");

    let failure = clone::is_shallow(not_a_clone.path()).expect_err("it is no clone");

    let CloneReadFailure::Unopened { clone, .. } = failure;
    assert_eq!(clone, not_a_clone.path());
}
