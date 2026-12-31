use {
    configuration::{BinaryName, PackageName},
    dotfiles_configurator::machine::{
        clone_reading::CloneReadFailure,
        local::{clone, workspace},
        workspace_reading::WorkspaceReadFailure,
    },
    git_names::Commit,
    git_reading::{Presence, Unreadable, Why},
    git2::{IndexAddOption, Repository, Signature},
    std::{fs, path::Path, sync::Arc},
    workspace_lock::{LockRefusal, ManifestRefusal},
};

struct TemporaryRepository {
    repository: Repository,
    directory: tempfile::TempDir,
}

impl TemporaryRepository {
    fn create() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        repository
            .remote("origin", "https://example.invalid/dotfiles.git")
            .unwrap();
        Self {
            repository,
            directory,
        }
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
        let mut index = self.repository.index().unwrap();
        index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = self.repository.find_tree(tree_id).unwrap();
        let signature = Signature::now("Alice", "alice@example.invalid").unwrap();
        let parents = match self
            .repository
            .head()
            .ok()
            .and_then(|head| head.peel_to_commit().ok())
        {
            Some(parent) => vec![parent],
            None => Vec::new(),
        };
        let parents: Vec<&git2::Commit> = parents.iter().collect();

        let id = self
            .repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                message,
                &tree,
                &parents,
            )
            .unwrap();
        Commit::try_from(id.to_string()).expect("a full commit")
    }

    fn push(&self) {
        let head = self.repository.head().unwrap();
        let branch = head.shorthand().unwrap().to_owned();
        let commit = head.peel_to_commit().unwrap();

        self.repository
            .reference(
                &format!("refs/remotes/origin/{branch}"),
                commit.id(),
                true,
                "pushed",
            )
            .unwrap();

        let mut configuration = self.repository.config().unwrap();
        configuration
            .set_str(&format!("branch.{branch}.remote"), "origin")
            .unwrap();
        configuration
            .set_str(
                &format!("branch.{branch}.merge"),
                &format!("refs/heads/{branch}"),
            )
            .unwrap();
    }

    fn head_revision(&self) -> Commit {
        Commit::try_from(
            self.repository
                .head()
                .unwrap()
                .peel_to_commit()
                .unwrap()
                .id()
                .to_string(),
        )
        .expect("a full commit")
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
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
    );
    repository.write("tools/alpha/src/main.rs", "fn main() {}\n");
    repository.write(
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\n",
    );
    repository.write("tools/beta/src/lib.rs", "pub fn beta() {}\n");
    repository.commit("the workspace");
    repository.push();
    repository
}

fn built_from_what_the_workspace_holds(
    repository: &TemporaryRepository,
    crate_name: &str,
    built_from: &Commit,
) -> bool {
    let crate_name = PackageName::try_from(crate_name).expect("a package name");
    let reading = workspace::read(repository.path()).unwrap().unwrap();
    let built = workspace::read_at(repository.path(), built_from).unwrap();

    built.get(&crate_name) == Some(&reading.members[&crate_name].desired)
}

fn alpha(repository: &TemporaryRepository, built_from: &Commit) -> bool {
    built_from_what_the_workspace_holds(repository, "alpha", built_from)
}

#[test]
fn the_desired_revision_is_the_commit_the_tracked_remote_branch_names() {
    let repository = workspace_holding_a_binary_and_a_library();

    let reading = workspace::read(repository.path()).unwrap().unwrap();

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

    let reading = workspace::read(repository.path()).unwrap().unwrap();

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
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n\n[dependencies]\nleft-pad = \"1\"\n",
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
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
    );
    repository.write("tools/alpha/src/main.rs", "fn main() {}\n");
    repository.write(
        "tools/delta/Cargo.toml",
        "[package]\nname = \"delta\"\nversion = \"0.1.0\"\n",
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
        "[package]\nname = \"epsilon\"\nversion = \"0.1.0\"\n",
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
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\n\n\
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

#[test]
fn a_member_inheriting_what_the_workspace_manifest_does_not_hold_refuses_the_workspace() {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write(
        "tools/beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\n\n\
         [dependencies]\nghost = { workspace = true }\n",
    );
    repository.commit("beta inherits what the workspace does not hold");
    repository.push();

    let failure = workspace::read(repository.path()).unwrap_err();

    let WorkspaceReadFailure::BindingRefused { directory, error } = &failure else {
        panic!("{failure:?}");
    };
    assert_eq!(directory, Path::new("tools/beta"));
    let ManifestRefusal::InheritsWhatTheWorkspaceDoesNotHold(key) = error.as_ref() else {
        panic!("{failure:?}");
    };
    assert_eq!(key, "workspace.dependencies.ghost");
}

fn refusal_of(lock: &str) -> Arc<LockRefusal> {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write("Cargo.lock", lock);
    repository.commit("a lock cargo did not write");
    repository.push();

    let failure = workspace::read(repository.path()).unwrap_err();
    let WorkspaceReadFailure::LockRefused(refusal) = failure else {
        panic!("{failure:?}");
    };
    refusal
}

#[test]
fn a_lock_naming_a_dependency_it_holds_no_entry_for_refuses_the_workspace() {
    let refusal = refusal_of(&lock_of(&[
        member_entry("alpha", &["ghost 1.0.0"]),
        member_entry("beta", &[]),
    ]));

    assert!(
        matches!(refusal.as_ref(), LockRefusal::Unresolvable(_)),
        "{refusal:?}"
    );
}

#[test]
fn a_lock_holding_no_entry_for_a_member_refuses_the_workspace() {
    let refusal = refusal_of(&lock_of(&[member_entry("beta", &[])]));

    let LockRefusal::NotExactlyOneEntryFor(member) = refusal.as_ref() else {
        panic!("{refusal:?}");
    };
    assert_eq!(member, "alpha");
}

fn workspace_where_alpha_declares(dependency_sections: &str) -> TemporaryRepository {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write(
        "tools/alpha/Cargo.toml",
        &format!("[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n\n{dependency_sections}"),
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
        "[package]\nname = \"gamma\"\nversion = \"0.1.0\"\n\n[dependencies]\nbeta = { path = \"../beta\" }\n",
    );
    repository.write("tools/gamma/src/lib.rs", "pub fn gamma() {}\n");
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

    let reading = workspace::read(repository.path()).unwrap().unwrap();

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
    repository.write("tools/alpha/Cargo.toml", "[package]\nname = \"alpha\"\n");
    repository.write("tools/alpha/src/main.rs", "fn main() {}\n");
    repository.commit("never pushed");

    let failure = workspace::read(repository.path()).unwrap_err();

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
    let head = repository.repository.head().unwrap().target().unwrap();
    repository.repository.set_head_detached(head).unwrap();

    let failure = workspace::read(repository.path()).unwrap_err();

    assert_eq!(
        failure.to_string(),
        format!(
            "the clone at {} has no branch checked out: its HEAD is at {head}",
            repository.path().display()
        )
    );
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
fn a_directory_holding_no_clone_is_refused_naming_it_rather_than_read_as_whole() {
    let not_a_clone = tempfile::tempdir().unwrap();

    let failure = clone::is_shallow(not_a_clone.path()).unwrap_err();

    let CloneReadFailure::Unopened { clone, .. } = failure;
    assert_eq!(clone, not_a_clone.path());
}

#[test]
fn a_commit_absent_from_the_clone_cannot_be_read() {
    let repository = workspace_holding_a_binary_and_a_library();
    let absent =
        Commit::try_from("0123456789012345678901234567890123456789").expect("a full commit");

    let failure = workspace::read_at(repository.path(), &absent).unwrap_err();

    let WorkspaceReadFailure::RevisionNotInClone { revision, .. } = failure else {
        panic!("{failure:?}");
    };
    assert_eq!(revision, absent);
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
        "[package]\nname = \"mining\"\nversion = \"0.1.0\"\n\n\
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

    let reading = workspace::read(repository.path()).unwrap().unwrap();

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
        "[package]\nname = \"gamma\"\nversion = \"0.1.0\"\n",
    );
    repository.write("apps/third/src/main.rs", "fn main() {}\n");
    repository.commit("a member under a glob");
    repository.push();

    let reading = workspace::read(repository.path()).unwrap().unwrap();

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

    let reading = workspace::read(repository.path()).unwrap().unwrap();

    assert!(
        reading
            .members
            .contains_key(&PackageName::try_from("alpha").expect("a package name"))
    );
}

#[test]
fn a_member_whose_binaries_directory_cannot_be_read_as_one_refuses_the_workspace() {
    let repository = workspace_holding_a_binary_and_a_library();
    repository.write("tools/alpha/src/bin", "not a directory at all\n");
    repository.commit("a file where the binaries directory belongs");
    repository.push();

    let failure = workspace::read(repository.path()).unwrap_err();

    let WorkspaceReadFailure::BinariesNotADirectory { directory, .. } = failure else {
        panic!("{failure:?}");
    };
    assert_eq!(directory, Path::new("tools/alpha/src/bin"));
}

#[test]
fn every_directory_under_a_parent_holding_a_manifest_at_the_tracked_revision_is_a_member() {
    let repository = TemporaryRepository::create();
    repository.write("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n");
    repository.write(
        "Cargo.lock",
        &lock_of(&[member_entry("a", &[]), member_entry("b", &[])]),
    );
    for name in ["a", "b"] {
        repository.write(
            &format!("tools/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
        );
        repository.write(&format!("tools/{name}/src/main.rs"), "fn main() {}\n");
    }
    repository.write("tools/notes/README.md", "no crate here\n");
    repository.write("tools/README.md", "a file beside the crates\n");
    repository.commit("the workspace");
    repository.push();
    repository.write(
        "tools/c/Cargo.toml",
        "[package]\nname = \"c\"\nversion = \"0.1.0\"\n",
    );
    repository.write("tools/c/src/main.rs", "fn main() {}\n");
    repository.commit("a crate not yet pushed");

    let reading = workspace::read(repository.path()).unwrap().unwrap();

    let members: Vec<String> = reading.members.keys().map(PackageName::to_string).collect();
    assert_eq!(members, vec!["a", "b"]);
}

#[test]
fn a_directory_holding_no_clone_yet_reports_no_workspace_rather_than_failing() {
    let directory = tempfile::tempdir().unwrap();

    let reading = workspace::read(directory.path()).unwrap();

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
