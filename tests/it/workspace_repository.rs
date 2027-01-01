use {
    crate::declarations::Reporting,
    cargo_workspace::Fingerprint,
    configuration::{BinaryName, Host, PackageName},
    dotfiles_configurator::{
        machine::{
            clone_reading::CloneReadFailure,
            local::{clone, workspace},
            workspace_reading::{WorkspaceReadFailure, WorkspaceReading},
        },
        reporting::RunKind,
    },
    git_names::Commit,
    git_reading::{OffBranch, Presence, Unreadable, Why},
    git_seeding::{a_repository, git, head_of},
    seeding::Seeding,
    std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
    },
};

struct TemporaryRepository {
    directory: tempfile::TempDir,
}

impl TemporaryRepository {
    fn create() -> Self {
        let directory = a_repository(&mut seeding::seeding!());
        git(
            directory.path(),
            &[
                "remote",
                "add",
                "origin",
                "https://example.invalid/dotfiles.git",
            ],
        );
        Self { directory }
    }

    fn path(&self) -> &Path {
        self.directory.path()
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn commit(&self, message: &str) -> Commit {
        git(self.path(), &["add", "--all"]);
        git(
            self.path(),
            &["commit", "--quiet", "--allow-empty", "--message", message],
        );
        self.head_revision()
    }

    fn push(&self) {
        git(
            self.path(),
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
        git(
            self.path(),
            &["branch", "--quiet", "--set-upstream-to", "origin/main"],
        );
    }

    fn head_revision(&self) -> Commit {
        head_of(self.path())
    }
}

fn member_entry(name: &str, dependencies: &[&str]) -> String {
    format!(
        "[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\ndependencies = [{}]\n",
        quoted(dependencies)
    )
}

fn registry_entry(name: &str, version: &str, dependencies: &[&str]) -> String {
    format!(
        "[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
         checksum = \"{}\"\ndependencies = [{}]\n",
        "ab".repeat(32),
        quoted(dependencies)
    )
}

fn quoted(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn lock_of(entries: &[String]) -> String {
    format!("version = 4\n\n{}", entries.join("\n"))
}

fn workspace_holding_a_binary_and_a_library() -> TemporaryRepository {
    let repository = TemporaryRepository::create();
    repository.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/beta\"]\n",
    );
    repository.write(
        "Cargo.lock",
        &lock_of(&[member_entry("alpha", &[]), member_entry("beta", &[])]),
    );
    repository.write(
        "tools/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("tools/alpha/src/main.rs", "fn main() {}\n");
    repository.write(
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("tools/beta/src/lib.rs", "pub fn beta() {}\n");
    repository.commit("the workspace");
    repository.push();
    repository
}

fn read(clone: &Path) -> Result<Option<WorkspaceReading>, WorkspaceReadFailure> {
    read_on(Host::Workstation, clone)
}

fn read_on(host: Host, clone: &Path) -> Result<Option<WorkspaceReading>, WorkspaceReadFailure> {
    let tracked = workspace::read(
        clone,
        &clone.join("no-cargo-home"),
        Reporting::opening(RunKind::Plan).report(),
    )?;
    Ok(tracked.map(|tracked| tracked.on(host)))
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

fn refused(repository: &TemporaryRepository, relative: &str, contents: &str) -> String {
    repository.write(relative, contents);
    repository.commit("what the workspace is refused for");
    repository.push();

    read(repository.path()).unwrap_err().to_string()
}

fn manifest_listing_hosts(crate_name: &str, hosts: &str) -> String {
    format!(
        "[package]\nname = \"{crate_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [package.metadata.dotfiles-configurator]\nhosts = {hosts}\n"
    )
}

#[test]
fn a_member_listing_an_unknown_host_refuses_the_workspace_naming_the_member() {
    for member in ["alpha", "beta"] {
        let said = refused(
            &workspace_holding_a_binary_and_a_library(),
            &format!("tools/{member}/Cargo.toml"),
            &manifest_listing_hosts(member, "[\"workstation\", \"mainframe\"]"),
        );

        assert!(
            said.contains(member) && said.contains("`mainframe`"),
            "{said}"
        );
    }
}

#[test]
fn a_member_is_read_on_the_hosts_it_lists_alone() {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write(
        "tools/alpha/Cargo.toml",
        &manifest_listing_hosts("alpha", "[\"workstation\"]"),
    );
    repository.commit("alpha is a workstation's");
    repository.push();

    let members_on = |host| -> Vec<String> {
        read_on(host, repository.path())
            .unwrap()
            .expect("a clone")
            .members
            .keys()
            .map(ToString::to_string)
            .collect()
    };
    assert_eq!(
        (members_on(Host::Workstation), members_on(Host::Cloud)),
        (vec!["alpha".to_owned()], Vec::new())
    );
}

#[test]
fn an_older_commit_yields_its_fingerprints_whatever_hosts_its_members_list() {
    let repository = workspace_holding_a_binary_and_a_library();
    let fingerprints_listing = |hosts| {
        repository.write(
            "tools/alpha/Cargo.toml",
            &manifest_listing_hosts("alpha", hosts),
        );
        let older = repository.commit("alpha lists hosts");
        read_at(repository.path(), &older)
            .unwrap()
            .into_keys()
            .map(|crate_name| crate_name.to_string())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        ["[\"cloud\"]", "[\"mainframe\"]", "[]"].map(fingerprints_listing),
        [["alpha"]; 3]
    );
}

#[test]
fn a_member_of_another_edition_refuses_the_whole_workspace_in_its_own_words() {
    let said = refused(
        &workspace_holding_a_binary_and_a_library(),
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );

    assert_eq!(
        said,
        "tools/beta/Cargo.toml states the edition \"2021\", where the one edition supported is 2024"
    );
}

#[test]
fn a_member_inheriting_what_the_workspace_manifest_does_not_hold_refuses_the_workspace() {
    let said = refused(
        &workspace_holding_a_binary_and_a_library(),
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nghost = { workspace = true }\n",
    );

    assert!(
        said.contains("tools/beta/Cargo.toml") && said.contains("workspace.dependencies.ghost"),
        "{said}"
    );
}

#[test]
fn a_lock_naming_a_dependency_it_holds_no_entry_for_refuses_the_workspace() {
    let said = refused(
        &workspace_holding_a_binary_and_a_library(),
        "Cargo.lock",
        &lock_of(&[
            member_entry("alpha", &["ghost 1.0.0"]),
            member_entry("beta", &[]),
        ]),
    );

    assert!(
        said.contains("ghost") && said.contains("holds no entry for it"),
        "{said}"
    );
}

#[test]
fn a_lock_holding_no_entry_for_a_member_refuses_the_workspace() {
    let said = refused(
        &workspace_holding_a_binary_and_a_library(),
        "Cargo.lock",
        &lock_of(&[member_entry("beta", &[])]),
    );

    assert_eq!(
        said,
        "Cargo.lock holds 0 entries for the member alpha, where it holds exactly one"
    );
}

#[test]
fn a_workspace_holding_no_lock_is_refused_naming_the_commit() {
    let repository = workspace_holding_a_binary_and_a_library();
    fs::remove_file(repository.path().join("Cargo.lock")).unwrap();
    let commit = repository.commit("the lock goes");
    repository.push();

    let failure = read(repository.path()).unwrap_err();

    assert_eq!(
        failure.to_string(),
        format!("it holds no Cargo.lock at {commit}")
    );
}

#[test]
fn a_file_no_section_declares_is_no_binary_where_inference_is_switched_off() {
    let repository = TemporaryRepository::create();
    repository.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/mining\"]\n",
    );
    repository.write("Cargo.lock", &lock_of(&[member_entry("mining", &[])]));
    repository.write(
        "tools/mining/Cargo.toml",
        "[package]\nname = \"mining\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         autobins = false\n\n[[bin]]\nname = \"sweep\"\npath = \"src/bin/sweep.rs\"\n",
    );
    for name in ["sweep", "scratch"] {
        repository.write(&format!("tools/mining/src/bin/{name}.rs"), "fn main() {}\n");
    }
    repository.commit("the workspace");
    repository.push();

    let reading = read(repository.path()).unwrap().unwrap();

    let binaries: Vec<&BinaryName> = reading
        .members
        .values()
        .flat_map(|member| &member.binaries)
        .collect();
    assert_eq!(binaries, [&BinaryName::try_from("sweep").unwrap()]);
}

struct MovedPin {
    repository: TemporaryRepository,
    cargo_home: tempfile::TempDir,
    pins: [Commit; 2],
    commits: [Commit; 2],
}

impl MovedPin {
    fn between_equal_contents(seeding: &mut Seeding) -> Self {
        let shared = git_seeding::a_repository(seeding);
        fs::write(
            shared.path().join("Cargo.toml"),
            "[package]\nname = \"clock\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        git_seeding::git(shared.path(), &["add", "--all"]);
        let first = git_seeding::a_commit(seeding)
            .holding("src/lib.rs", "")
            .made_in(shared.path());
        let second = git_seeding::a_commit(seeding)
            .empty()
            .made_in(shared.path());
        let cargo_home = tempfile::tempdir().unwrap();
        let database = cargo_home.path().join("git").join("db").join("shared-0");
        fs::create_dir_all(&database).unwrap();
        git_seeding::git(
            &database,
            &[
                "clone",
                "--quiet",
                "--bare",
                &git_seeding::file_url_of(shared.path()),
                ".",
            ],
        );
        let repository = workspace_holding_a_binary_and_a_library();
        let commits = [&first, &second].map(|pin| alpha_pinning_clock_at(&repository, pin));
        Self {
            repository,
            cargo_home,
            pins: [first, second],
            commits,
        }
    }

    fn database(&self, name: &str) -> PathBuf {
        self.cargo_home.path().join("git").join("db").join(name)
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
            .unwrap()
        });
        PinComparison {
            equal: before == after,
            faults: fs::read_to_string(reporting.report().log_path())
                .unwrap()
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

impl PinComparison {
    #[track_caller]
    fn names_a_fault_for_each_pin(&self, pins: &[Commit; 2], at: &Path) {
        assert_eq!(self.faults.len(), 2, "{:?}", self.faults);
        for (fault, pin) in self.faults.iter().zip(pins) {
            assert!(fault.contains(&pin.to_string()), "{fault}");
            assert!(fault.contains(&at.display().to_string()), "{fault}");
        }
    }
}

fn alpha_pinning_clock_at(repository: &TemporaryRepository, pin: &Commit) -> Commit {
    let address = "https://example.invalid/shared";
    repository.write(
        "tools/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nclock = { workspace = true }\n",
    );
    repository.write(
        "Cargo.toml",
        &format!(
            "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/beta\"]\n\n\
             [workspace.dependencies]\nclock = {{ git = \"{address}\", rev = \"{pin}\" }}\n"
        ),
    );
    repository.write(
        "Cargo.lock",
        &lock_of(&[
            member_entry("alpha", &["clock"]),
            member_entry("beta", &[]),
            format!(
                "[[package]]\nname = \"clock\"\nversion = \"0.1.0\"\n\
                 source = \"git+{address}?rev={pin}#{pin}\"\n"
            ),
        ]),
    );
    repository.commit("the pin moves")
}

#[test]
fn a_moved_pin_is_compared_by_what_cargo_fetched_and_by_its_commit_where_cargo_holds_none() {
    let moved = MovedPin::between_equal_contents(&mut seeding::seeding!());

    let fetched = moved.compared_through(moved.cargo_home.path());
    let never_fetched = moved.compared_through(&moved.cargo_home.path().join("empty"));

    assert!(fetched.equal);
    assert!(!never_fetched.equal);
    assert_eq!(fetched.faults, Vec::<String>::new());
    assert_eq!(never_fetched.faults, Vec::<String>::new());
}

#[test]
fn a_damaged_database_is_no_fault_where_another_holds_the_pin() {
    let moved = MovedPin::between_equal_contents(&mut seeding::seeding!());
    fs::create_dir_all(moved.database("damaged-0")).unwrap();

    let compared = moved.compared_through(moved.cargo_home.path());

    assert!(compared.equal);
    assert_eq!(compared.faults, Vec::<String>::new());
}

#[test]
fn a_damaged_database_is_logged_with_the_pin_no_other_holds() {
    let moved = MovedPin::between_equal_contents(&mut seeding::seeding!());
    let database = moved.database("shared-0");
    fs::remove_file(database.join("HEAD")).unwrap();

    let compared = moved.compared_through(moved.cargo_home.path());

    assert!(!compared.equal);
    compared.names_a_fault_for_each_pin(&moved.pins, &database);
}

#[test]
fn a_damaged_database_beneath_another_repository_is_not_answered_for_by_it() {
    let moved = MovedPin::between_equal_contents(&mut seeding::seeding!());
    let database = moved.database("shared-0");
    let enclosing = moved.cargo_home.path().join(".git");
    git_seeding::git(&database, &["config", "core.bare", "false"]);
    fs::rename(&database, &enclosing).unwrap();
    fs::create_dir_all(&database).unwrap();

    let compared = moved.compared_through(moved.cargo_home.path());

    assert!(!compared.equal);
    compared.names_a_fault_for_each_pin(&moved.pins, &database);
}

#[test]
fn databases_that_cannot_be_listed_are_logged_with_the_pin() {
    let moved = MovedPin::between_equal_contents(&mut seeding::seeding!());
    let databases = moved
        .cargo_home
        .path()
        .join("no-folder")
        .join("git")
        .join("db");
    fs::create_dir_all(databases.parent().unwrap()).unwrap();
    fs::write(&databases, "").unwrap();

    let compared = moved.compared_through(&moved.cargo_home.path().join("no-folder"));

    assert!(!compared.equal);
    compared.names_a_fault_for_each_pin(&moved.pins, &databases);
}

#[test]
fn a_commit_absent_from_the_clone_cannot_be_read() {
    let repository = workspace_holding_a_binary_and_a_library();
    let absent =
        Commit::try_from("0123456789abcdef0123456789abcdef01234567").expect("a full commit");

    let failure = read_at(repository.path(), &absent).unwrap_err();

    assert_eq!(
        failure.to_string(),
        "0123456789abcdef0123456789abcdef01234567 is not in this clone"
    );
}

#[test]
fn an_id_naming_a_tree_cannot_be_read_as_a_commit() {
    let repository = workspace_holding_a_binary_and_a_library();
    let tree = git_seeding::git(repository.path(), &["rev-parse", "HEAD^{tree}"]);
    let named = Commit::try_from(tree.clone()).expect("a full id");

    let failure = read_at(repository.path(), &named).unwrap_err();

    assert_eq!(
        failure.to_string(),
        format!("{tree} names a tree in this clone rather than a commit")
    );
}

fn built_from_what_the_workspace_holds(
    repository: &TemporaryRepository,
    crate_name: &str,
    built_from: &Commit,
) -> bool {
    let crate_name = PackageName::try_from(crate_name).expect("a package name");
    let reading = read(repository.path()).unwrap().unwrap();
    let built = read_at(repository.path(), built_from).unwrap();

    built.get(&crate_name) == Some(&reading.members[&crate_name].desired)
}

fn alpha(repository: &TemporaryRepository, built_from: &Commit) -> bool {
    built_from_what_the_workspace_holds(repository, "alpha", built_from)
}

#[test]
fn the_desired_revision_is_the_commit_the_tracked_remote_branch_names() {
    let repository = workspace_holding_a_binary_and_a_library();

    let reading = read(repository.path()).unwrap().unwrap();

    assert_eq!(reading.revision, repository.head_revision());
}

#[test]
fn a_commit_that_has_not_been_pushed_is_not_what_a_crate_is_installed_from() {
    let repository = workspace_holding_a_binary_and_a_library();
    let pushed = repository.head_revision();
    repository.write(
        "tools/alpha/src/main.rs",
        "fn main() { println!(\"new\") }\n",
    );
    let unpushed = repository.commit("work in progress");

    let reading = read(repository.path()).unwrap().unwrap();

    assert_eq!(reading.revision, pushed);
    assert_ne!(reading.revision, unpushed);
}

#[test]
fn a_commit_touching_nothing_the_crate_is_built_from_leaves_it_converged() {
    let repository = workspace_holding_a_binary_and_a_library();
    let installed_from = repository.head_revision();
    repository.write("README.md", "a change to something else entirely\n");
    repository.commit("unrelated");
    repository.push();

    assert!(alpha(&repository, &installed_from));
}

fn alpha_through_left_pad_and_pad_core_on_pad_bytes(pad_bytes_version: &str) -> String {
    lock_of(&[
        member_entry("alpha", &["left-pad"]),
        member_entry("beta", &[]),
        registry_entry("left-pad", "1.3.0", &["pad-core"]),
        registry_entry("pad-core", "1.0.0", &["pad-bytes"]),
        registry_entry("pad-bytes", pad_bytes_version, &[]),
    ])
}

#[test]
fn a_new_version_of_a_dependency_several_levels_beneath_it_drifts_it() {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write(
        "tools/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nleft-pad = \"1\"\n",
    );
    repository.write(
        "Cargo.lock",
        &alpha_through_left_pad_and_pad_core_on_pad_bytes("1.0.0"),
    );
    repository.commit("alpha pads");
    repository.push();
    let installed_from = repository.head_revision();
    repository.write(
        "Cargo.lock",
        &alpha_through_left_pad_and_pad_core_on_pad_bytes("1.0.1"),
    );
    repository.commit("bump pad-bytes");
    repository.push();

    assert!(!alpha(&repository, &installed_from));
}

fn workspace_of_two_tools() -> TemporaryRepository {
    let repository = TemporaryRepository::create();
    repository.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/delta\"]\n",
    );
    repository.write(
        "tools/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("tools/alpha/src/main.rs", "fn main() {}\n");
    repository.write(
        "tools/delta/Cargo.toml",
        "[package]\nname = \"delta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("tools/delta/src/main.rs", "fn main() {}\n");
    repository.write(
        "Cargo.lock",
        &lock_of(&[member_entry("alpha", &[]), member_entry("delta", &[])]),
    );
    repository.commit("two tools");
    repository.push();
    repository
}

fn tools_converged_once_the_workspace_manifest_reads(
    manifest: &str,
    locked_members: &[&str],
) -> Vec<bool> {
    let repository = workspace_of_two_tools();
    let installed_from = repository.head_revision();
    repository.write("Cargo.toml", manifest);
    repository.write(
        "tools/epsilon/Cargo.toml",
        "[package]\nname = \"epsilon\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("tools/epsilon/src/main.rs", "fn main() {}\n");
    let entries: Vec<String> = locked_members
        .iter()
        .map(|name| member_entry(name, &[]))
        .collect();
    repository.write("Cargo.lock", &lock_of(&entries));
    repository.commit("the workspace manifest changes");
    repository.push();

    ["alpha", "delta"]
        .iter()
        .map(|name| built_from_what_the_workspace_holds(&repository, name, &installed_from))
        .collect()
}

#[test]
fn a_member_added_to_the_workspace_leaves_every_existing_tool_converged() {
    let converged = tools_converged_once_the_workspace_manifest_reads(
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/delta\", \"tools/epsilon\"]\n",
        &["alpha", "delta", "epsilon"],
    );

    assert_eq!(converged, vec![true, true]);
}

#[test]
fn a_release_profile_change_drifts_every_tool() {
    let converged = tools_converged_once_the_workspace_manifest_reads(
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/delta\"]\n\n[profile.release]\nlto = true\n",
        &["alpha", "delta"],
    );

    assert_eq!(converged, vec![false, false]);
}

fn workspace_depending_on(left_pad_version: &str) -> String {
    format!(
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/beta\"]\n\n\
         [workspace.dependencies]\nleft-pad = \"{left_pad_version}\"\n"
    )
}

fn alpha_once_the_left_pad_beta_inherits_changes(alpha_dependency_sections: &str) -> bool {
    let repository = workspace_where_alpha_declares(alpha_dependency_sections);
    repository.write("Cargo.toml", &workspace_depending_on("1.3.0"));
    repository.write(
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nleft-pad = { workspace = true }\n",
    );
    repository.commit("beta inherits left-pad");
    repository.push();
    let installed_from = repository.head_revision();
    repository.write("Cargo.toml", &workspace_depending_on("1.4.0"));
    repository.commit("bump the left-pad the workspace declares");
    repository.push();

    alpha(&repository, &installed_from)
}

#[test]
fn an_edit_to_a_workspace_dependency_only_another_member_inherits_leaves_it_converged() {
    assert!(alpha_once_the_left_pad_beta_inherits_changes(""));
}

#[test]
fn an_edit_to_what_a_crate_it_depends_on_by_path_inherits_drifts_it() {
    assert!(!alpha_once_the_left_pad_beta_inherits_changes(
        "[dependencies]\nbeta = { path = \"../beta\" }\n"
    ));
}

fn workspace_where_alpha_declares(dependency_sections: &str) -> TemporaryRepository {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write(
        "tools/alpha/Cargo.toml",
        &format!("[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n{dependency_sections}"),
    );
    repository.commit("alpha declares its dependencies");
    repository.push();
    repository
}

fn alpha_once_beta_changes(repository: &TemporaryRepository) -> bool {
    let installed_from = repository.head_revision();
    repository.write(
        "tools/beta/src/lib.rs",
        "pub fn beta() { println!(\"changed\") }\n",
    );
    repository.commit("change beta");
    repository.push();

    alpha(repository, &installed_from)
}

#[test]
fn a_commit_changing_a_workspace_crate_it_depends_on_by_path_drifts_it() {
    let repository =
        workspace_where_alpha_declares("[dependencies]\nbeta = { path = \"../beta\" }\n");

    assert!(!alpha_once_beta_changes(&repository));
}

#[test]
fn a_commit_changing_a_crate_its_dependency_depends_on_drifts_it() {
    let repository =
        workspace_where_alpha_declares("[dependencies]\ngamma = { path = \"../gamma\" }\n");
    repository.write(
        "tools/gamma/Cargo.toml",
        "[package]\nname = \"gamma\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbeta = { path = \"../beta\" }\n",
    );
    repository.write("tools/gamma/src/lib.rs", "pub fn gamma() {}\n");
    repository.write(
        "Cargo.lock",
        &lock_of(&[
            member_entry("alpha", &["gamma"]),
            member_entry("beta", &[]),
            member_entry("gamma", &["beta"]),
        ]),
    );
    repository.commit("gamma sits between alpha and beta");
    repository.push();

    assert!(!alpha_once_beta_changes(&repository));
}

#[test]
fn a_commit_changing_a_crate_inherited_from_the_workspace_dependencies_drifts_it() {
    let repository =
        workspace_where_alpha_declares("[dependencies]\nbeta = { workspace = true }\n");
    repository.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"tools/beta\"]\n\n[workspace.dependencies]\nbeta = { path = \"tools/beta\" }\n",
    );
    repository.commit("the workspace declares beta");
    repository.push();

    assert!(!alpha_once_beta_changes(&repository));
}

#[test]
fn a_commit_changing_a_crate_it_depends_on_for_one_platform_drifts_it() {
    let repository = workspace_where_alpha_declares(
        "[target.'cfg(windows)'.dependencies]\nbeta = { path = \"../beta\" }\n",
    );

    assert!(!alpha_once_beta_changes(&repository));
}

#[test]
fn a_commit_changing_a_crate_it_depends_on_to_build_drifts_it() {
    let repository =
        workspace_where_alpha_declares("[build-dependencies]\nbeta = { path = \"../beta\" }\n");

    assert!(!alpha_once_beta_changes(&repository));
}

#[test]
fn a_commit_changing_a_crate_only_its_tests_depend_on_leaves_it_converged() {
    let repository =
        workspace_where_alpha_declares("[dev-dependencies]\nbeta = { path = \"../beta\" }\n");

    assert!(alpha_once_beta_changes(&repository));
}

#[test]
fn a_member_that_builds_no_binary_is_not_reported_as_a_member() {
    let repository = workspace_holding_a_binary_and_a_library();

    let reading = read(repository.path()).unwrap().unwrap();

    assert!(
        reading
            .members
            .contains_key(&PackageName::try_from("alpha").expect("a package name"))
    );
    assert!(
        !reading
            .members
            .contains_key(&PackageName::try_from("beta").expect("a package name"))
    );
}

#[test]
fn a_branch_that_tracks_no_remote_is_refused_rather_than_read_from_the_local_commit() {
    let repository = TemporaryRepository::create();
    repository.write("Cargo.toml", "[workspace]\nmembers = [\"tools/alpha\"]\n");
    repository.write("Cargo.lock", "version = 4\n");
    repository.write(
        "tools/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nedition = \"2024\"\n",
    );
    repository.write("tools/alpha/src/main.rs", "fn main() {}\n");
    repository.commit("never pushed");

    let failure = read(repository.path()).unwrap_err();

    let WorkspaceReadFailure::Untracked {
        clone,
        why: Why::NoUpstream { .. },
    } = failure
    else {
        panic!("{failure:?}");
    };
    assert_eq!(clone, repository.path());
}

#[test]
fn a_clone_checked_out_at_a_commit_rather_than_a_branch_is_refused_naming_the_clone() {
    let repository = workspace_holding_a_binary_and_a_library();
    let head = repository.head_revision();
    git(repository.path(), &["switch", "--quiet", "--detach"]);

    let failure = read(repository.path()).unwrap_err();

    let WorkspaceReadFailure::Untracked {
        clone,
        why: Why::NotABranch {
            head: OffBranch::Detached(at),
        },
    } = failure
    else {
        panic!("{failure:?}");
    };
    assert_eq!((clone.as_path(), at), (repository.path(), head));
}

#[test]
fn a_clone_holding_its_whole_history_is_not_shallow() {
    let repository = workspace_holding_a_binary_and_a_library();

    assert!(!clone::is_shallow(repository.path()).unwrap());
}

#[test]
fn a_clone_cut_to_one_commit_is_shallow() {
    let origin = TemporaryRepository::create();
    for word in ["one", "two", "three"] {
        origin.write("README.md", word);
        origin.commit(word);
    }
    let cut = tempfile::tempdir().unwrap();
    git_seeding::git(
        cut.path(),
        &[
            "clone",
            "--quiet",
            "--depth",
            "1",
            &git_seeding::file_url_of(origin.path()),
            ".",
        ],
    );

    assert!(clone::is_shallow(cut.path()).unwrap());
}

#[test]
fn a_directory_beneath_a_clone_is_not_itself_a_clone() {
    let repository = workspace_holding_a_binary_and_a_library();
    let beneath = repository.path().join("tools");

    let failure = clone::is_shallow(&beneath).unwrap_err();

    let CloneReadFailure::Unopened { clone, .. } = failure;
    assert_eq!(clone, beneath);
}

#[test]
fn a_clone_whose_git_directory_is_damaged_never_answers_from_the_repository_enclosing_it() {
    let enclosing = workspace_holding_a_binary_and_a_library();
    let held = enclosing.head_revision();
    let damaged = enclosing.path().join("clones").join("damaged");
    fs::create_dir_all(damaged.join(".git")).unwrap();

    for refusal in [
        read(&damaged).unwrap_err(),
        read_at(&damaged, &held).unwrap_err(),
    ] {
        let WorkspaceReadFailure::CloneUnreadable { clone, .. } = refusal else {
            panic!("{refusal:?}");
        };
        assert_eq!(clone, damaged);
    }
    for refusal in [
        workspace::resolve_commit(&damaged, &held)
            .unwrap_err()
            .to_string(),
        clone::is_shallow(&damaged).unwrap_err().to_string(),
    ] {
        assert!(
            refusal.contains(&damaged.display().to_string()),
            "{refusal}"
        );
    }
}

#[test]
fn a_directory_holding_no_clone_is_refused_naming_it_rather_than_read_as_whole() {
    let not_a_clone = tempfile::tempdir().unwrap();

    let failure = clone::is_shallow(not_a_clone.path()).unwrap_err();

    let CloneReadFailure::Unopened { clone, .. } = failure;
    assert_eq!(clone, not_a_clone.path());
}

#[test]
fn a_member_is_read_with_every_binary_it_declares() {
    let repository = TemporaryRepository::create();
    repository.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/mining\"]\n",
    );
    repository.write("Cargo.lock", &lock_of(&[member_entry("mining", &[])]));
    repository.write(
        "tools/mining/Cargo.toml",
        "[package]\nname = \"mining\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [[bin]]\nname = \"sweep\"\npath = \"src/bin/sweep/main.rs\"\n\n\
         [[bin]]\nname = \"tool-use-statistics\"\npath = \"src/bin/tool_use_statistics.rs\"\n",
    );
    repository.write("tools/mining/src/bin/sweep/main.rs", "fn main() {}\n");
    repository.write(
        "tools/mining/src/bin/tool_use_statistics.rs",
        "fn main() {}\n",
    );
    repository.commit("the workspace");
    repository.push();

    let reading = read(repository.path()).unwrap().unwrap();

    let binaries: Vec<String> = reading.members
        [&PackageName::try_from("mining").expect("a package name")]
        .binaries
        .iter()
        .map(BinaryName::to_string)
        .collect();
    assert_eq!(binaries, vec!["sweep", "tool-use-statistics"]);
}

#[test]
fn a_members_directory_is_the_one_its_workspace_lists_it_in_whatever_its_crate_is_named() {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"tools/alpha\", \"apps/*\"]\n",
    );
    repository.write(
        "Cargo.lock",
        &lock_of(&[member_entry("alpha", &[]), member_entry("gamma", &[])]),
    );
    repository.write(
        "apps/third/Cargo.toml",
        "[package]\nname = \"gamma\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("apps/third/src/main.rs", "fn main() {}\n");
    repository.commit("a member under a glob");
    repository.push();

    let reading = read(repository.path()).unwrap().unwrap();

    let directories: Vec<(&str, &std::path::Path)> = reading
        .members
        .iter()
        .map(|(crate_name, member)| (crate_name.as_ref(), member.directory.as_path()))
        .collect();
    assert_eq!(
        directories,
        [
            ("alpha", std::path::Path::new("tools/alpha")),
            ("gamma", std::path::Path::new("apps/third")),
        ]
    );
}

#[test]
fn a_member_holding_no_binaries_directory_is_read_rather_than_refused() {
    let repository = workspace_holding_a_binary_and_a_library();

    let reading = read(repository.path()).unwrap().unwrap();

    assert!(
        reading
            .members
            .contains_key(&PackageName::try_from("alpha").expect("a package name"))
    );
}

#[test]
fn every_directory_a_member_glob_lists_at_the_tracked_revision_is_a_member() {
    let repository = TemporaryRepository::create();
    repository.write("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n");
    repository.write(
        "Cargo.lock",
        &lock_of(&[member_entry("a", &[]), member_entry("b", &[])]),
    );
    for name in ["a", "b"] {
        repository.write(
            &format!("tools/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        );
        repository.write(&format!("tools/{name}/src/main.rs"), "fn main() {}\n");
    }
    repository.write("tools/README.md", "a file beside the crates\n");
    repository.commit("the workspace");
    repository.push();
    repository.write(
        "tools/c/Cargo.toml",
        "[package]\nname = \"c\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repository.write("tools/c/src/main.rs", "fn main() {}\n");
    repository.commit("a crate not yet pushed");

    let reading = read(repository.path()).unwrap().unwrap();

    let members: Vec<String> = reading.members.keys().map(PackageName::to_string).collect();
    assert_eq!(members, vec!["a", "b"]);
}

#[test]
fn a_directory_holding_no_clone_yet_reports_no_workspace_rather_than_failing() {
    let directory = tempfile::tempdir().unwrap();

    let reading = read(directory.path()).unwrap();

    assert_eq!(reading, None);
}

#[test]
fn a_commit_the_clone_holds_resolves_even_where_no_branch_was_pushed() {
    let repository = TemporaryRepository::create();
    repository.write("README.md", "a commit\n");
    let commit = repository.commit("a commit");

    assert_eq!(
        workspace::resolve_commit(repository.path(), &commit).unwrap(),
        Presence::Present
    );
}

#[test]
fn a_commit_the_clone_does_not_hold_is_absent_from_it() {
    let repository = TemporaryRepository::create();
    repository.write("README.md", "a commit\n");
    repository.commit("a commit");
    let elsewhere =
        Commit::try_from("0123456789abcdef0123456789abcdef01234567").expect("a full commit");

    let resolved = workspace::resolve_commit(repository.path(), &elsewhere);

    assert_eq!(resolved.unwrap(), Presence::Absent);
}

#[test]
fn a_directory_that_is_not_a_clone_cannot_be_asked_for_a_commit() {
    let directory = tempfile::tempdir().unwrap();
    let commit =
        Commit::try_from("0123456789abcdef0123456789abcdef01234567").expect("a full commit");

    let resolved = workspace::resolve_commit(directory.path(), &commit);

    assert!(
        matches!(
            &resolved,
            Err(Unreadable::Repository { holding, .. }) if holding == directory.path()
        ),
        "{resolved:?}"
    );
}
