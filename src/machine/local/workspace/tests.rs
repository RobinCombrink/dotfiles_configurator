use {
    super::*,
    cargo_workspace::WorkingTree,
    git_reading::{RepositoryFault, Why},
    machine_manifest_document::Host,
    tempfile::TempDir,
};

const COMMIT: &str = "2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";

fn commit() -> Commit {
    Commit::try_from(COMMIT).expect("a full commit")
}

struct Files {
    directory: TempDir,
}

impl Files {
    fn of_a_binary_and_a_library() -> Self {
        Self::of_members(&["tools/alpha", "tools/beta"])
            .holding("Cargo.lock", &lock_of(&["alpha", "beta"]))
            .holding("tools/alpha/Cargo.toml", &manifest("alpha", ""))
            .holding("tools/alpha/src/main.rs", "fn main() {}\n")
            .holding("tools/beta/Cargo.toml", &manifest("beta", ""))
            .holding("tools/beta/src/lib.rs", "pub fn beta() {}\n")
    }

    fn of_members(members: &[&str]) -> Self {
        let directory = tempfile::tempdir().expect("a directory");
        Self { directory }.holding(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"2\"\nmembers = {members:?}\n"),
        )
    }

    fn holding(self, path: &str, content: &str) -> Self {
        let located = self.directory.path().join(path);
        fs::create_dir_all(located.parent().expect("a parent")).expect("a directory");
        fs::write(located, content).expect("a file");
        self
    }

    fn workspace(&self) -> Workspace<WorkingTree> {
        loaded(WorkingTree::at(self.directory.path())).expect("the workspace loads")
    }

    fn refusal(&self) -> String {
        let workspace = match loaded(WorkingTree::at(self.directory.path())) {
            Ok(workspace) => workspace,
            Err(refusal) => return refusal.to_string(),
        };
        match Installed::on_their_hosts(&workspace, &commit()) {
            Ok(_) => panic!("the workspace is not refused"),
            Err(refusal) => refusal.to_string(),
        }
    }
}

fn manifest(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{rest}")
}

fn listing_hosts(name: &str, hosts: &str) -> String {
    manifest(
        name,
        &format!("\n[package.metadata.dotfiles-configurator]\nhosts = {hosts}\n"),
    )
}

fn lock_of(members: &[&str]) -> String {
    let entries: String = members
        .iter()
        .map(|name| format!("\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n"))
        .collect();
    format!("version = 4\n{entries}")
}

fn names_and_binaries<Carried>(
    installed: &Installed<'_, WorkingTree, Carried>,
) -> Vec<(String, Vec<String>)> {
    installed
        .members
        .iter()
        .map(|installed| {
            (
                installed.member.name().to_string(),
                installed.binaries.iter().map(ToString::to_string).collect(),
            )
        })
        .collect()
}

#[track_caller]
fn installed_from(files: &Files) -> Vec<(String, Vec<String>)> {
    let workspace = files.workspace();
    let installed =
        Installed::on_their_hosts(&workspace, &commit()).expect("the workspace is read");
    names_and_binaries(&installed)
}

fn built(member: &str, binaries: &[&str]) -> (String, Vec<String>) {
    (
        member.to_owned(),
        binaries.iter().map(|&binary| binary.to_owned()).collect(),
    )
}

#[test]
fn a_member_that_builds_no_binary_is_not_installed() {
    assert_eq!(
        installed_from(&Files::of_a_binary_and_a_library()),
        [built("alpha", &["alpha"])]
    );
}

#[test]
fn a_member_is_installed_with_every_binary_it_declares() {
    let files = Files::of_members(&["tools/mining"])
        .holding("Cargo.lock", &lock_of(&["mining"]))
        .holding(
            "tools/mining/Cargo.toml",
            &manifest(
                "mining",
                "\n[[bin]]\nname = \"sweep\"\npath = \"src/bin/sweep/main.rs\"\n\n\
                 [[bin]]\nname = \"tool-use-statistics\"\npath = \"src/bin/tool_use_statistics.rs\"\n",
            ),
        )
        .holding("tools/mining/src/bin/sweep/main.rs", "fn main() {}\n")
        .holding(
            "tools/mining/src/bin/tool_use_statistics.rs",
            "fn main() {}\n",
        );

    assert_eq!(
        installed_from(&files),
        [built("mining", &["sweep", "tool-use-statistics"])]
    );
}

#[test]
fn a_member_is_installed_on_the_hosts_it_lists_alone() {
    let files = Files::of_a_binary_and_a_library().holding(
        "tools/alpha/Cargo.toml",
        &listing_hosts("alpha", "[\"workstation\"]"),
    );
    let workspace = files.workspace();

    let installed = Installed::on_their_hosts(&workspace, &commit()).expect("it is read");

    let hosts: Vec<[bool; 2]> = installed
        .members
        .iter()
        .map(|member| [Host::Workstation, Host::Cloud].map(|host| member.carried.includes(host)))
        .collect();
    assert_eq!(hosts, [[true, false]]);
}

#[test]
fn a_member_listing_an_unknown_host_refuses_the_workspace_naming_the_member() {
    for member in ["alpha", "beta"] {
        let said = Files::of_a_binary_and_a_library()
            .holding(
                &format!("tools/{member}/Cargo.toml"),
                &listing_hosts(member, "[\"workstation\", \"mainframe\"]"),
            )
            .refusal();

        assert!(
            said.contains(member) && said.contains("`mainframe`"),
            "{said}"
        );
    }
}

#[test]
fn whatever_hosts_its_members_list_an_older_commit_yields_them() {
    for hosts in ["[\"cloud\"]", "[\"mainframe\"]", "[]"] {
        let files = Files::of_a_binary_and_a_library()
            .holding("tools/alpha/Cargo.toml", &listing_hosts("alpha", hosts));
        let workspace = files.workspace();

        let installed = Installed::whatever_their_hosts(&workspace, &commit()).expect("it is read");

        assert_eq!(
            names_and_binaries(&installed),
            [built("alpha", &["alpha"])],
            "{hosts}"
        );
    }
}

#[test]
fn a_member_of_another_edition_refuses_the_whole_workspace_in_its_own_words() {
    let files = Files::of_a_binary_and_a_library().holding(
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );

    assert_eq!(
        files.refusal(),
        "tools/beta/Cargo.toml states the edition \"2021\", where the one edition supported is 2024"
    );
}

#[test]
fn a_member_inheriting_what_the_workspace_manifest_does_not_hold_refuses_the_workspace() {
    let said = Files::of_a_binary_and_a_library()
        .holding(
            "tools/beta/Cargo.toml",
            &manifest("beta", "\n[dependencies]\nghost = { workspace = true }\n"),
        )
        .refusal();

    assert!(
        said.contains("tools/beta/Cargo.toml") && said.contains("workspace.dependencies.ghost"),
        "{said}"
    );
}

#[test]
fn a_lock_holding_no_entry_for_a_member_refuses_the_workspace() {
    let files = Files::of_a_binary_and_a_library().holding("Cargo.lock", &lock_of(&["beta"]));

    assert_eq!(
        files.refusal(),
        "Cargo.lock holds 0 entries for the member alpha, where it holds exactly one"
    );
}

#[test]
fn a_workspace_holding_no_lock_is_refused_naming_the_commit() {
    let files = Files::of_members(&["tools/alpha"])
        .holding("tools/alpha/Cargo.toml", &manifest("alpha", ""))
        .holding("tools/alpha/src/main.rs", "fn main() {}\n");

    assert_eq!(
        files.refusal(),
        format!("it holds no Cargo.lock at {COMMIT}")
    );
}

#[test]
fn a_clone_tracking_no_commit_is_refused_naming_it_and_why() {
    let clone = Path::new("clones/dotfiles");
    let branch = "main".try_into().expect("a branch name");

    let refusal = commit_tracked_by(clone, Tracking::Untracked(Why::NoUpstream { branch }))
        .expect_err("it tracks nothing");

    let WorkspaceReadFailure::Untracked {
        clone: refused,
        why: Why::NoUpstream { branch },
    } = refusal
    else {
        panic!("{refusal:?}");
    };
    assert_eq!((refused.as_path(), branch.as_str()), (clone, "main"));
}

fn damaged(database: &str) -> (PathBuf, Result<Option<&'static str>, Unreadable>) {
    let database = PathBuf::from(database);
    let unreadable = Unreadable::Repository {
        holding: database.clone(),
        fault: RepositoryFault::OwnedByAnotherUser,
    };
    (database, Err(unreadable))
}

#[test]
fn a_damaged_database_is_no_fault_where_another_holds_the_pin() {
    let found = first_holding([
        damaged("damaged-0"),
        ("empty-0".into(), Ok(None)),
        ("shared-0".into(), Ok(Some("the first"))),
        ("shared-1".into(), Ok(Some("the second"))),
        damaged("damaged-1"),
    ]);

    assert_eq!(found.expect("one holds it"), Some("the first"));
}

#[test]
fn every_damaged_database_is_a_fault_where_none_holds_the_pin() {
    let found = first_holding([
        damaged("damaged-0"),
        ("empty-0".into(), Ok(None)),
        damaged("damaged-1"),
    ]);

    let said = found.expect_err("neither was read").to_string();
    assert!(
        said.contains("damaged-0: ") && said.contains("; damaged-1: "),
        "{said}"
    );
}

#[test]
fn a_pin_no_database_holds_is_held_by_none() {
    let found = first_holding::<&str>([("empty-0".into(), Ok(None))]);

    assert_eq!(found.expect("every one was read"), None);
}

#[test]
fn databases_that_cannot_be_listed_are_a_fault_naming_their_directory() {
    let cargo_home = tempfile::tempdir().expect("a directory");
    let databases = cargo_home.path().join("git").join("db");
    fs::create_dir_all(cargo_home.path().join("git")).expect("a directory");
    fs::write(&databases, "").expect("a file");

    let fault = databases_beneath(cargo_home.path()).expect_err("a file is no directory");

    let said = fault.to_string();
    assert!(
        said.starts_with(&format!("{} could not be listed: ", databases.display())),
        "{said}"
    );
}

#[test]
fn a_cargo_home_that_fetched_nothing_holds_no_database() {
    let cargo_home = tempfile::tempdir().expect("a directory");

    let databases = databases_beneath(cargo_home.path()).expect("an absent directory is none");

    assert_eq!(databases, BTreeSet::new());
}
