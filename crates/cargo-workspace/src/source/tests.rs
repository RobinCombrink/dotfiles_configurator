use std::ffi::OsString;
use std::path::Path;

use git_reading::{Repository, TreeId};

use crate::seeders::{Fixture, named, package, root_cargo_locates_from};
use crate::{
    AtCommit, EDITION, Fault, LoadRefusal, MemberDirectory, UnsupportedLayout, WorkingTree,
    Workspace,
};

#[test]
fn the_root_containing_a_member_is_the_nearest_manifest_declaring_a_workspace() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package("tools/gate", &package(&mut seeding, "gate"));

    let found =
        WorkingTree::containing(&fixture.path().join("tools/gate/src")).expect("a root is found");

    assert_eq!(found.root(), fixture.path());
}

fn names_its_workspace(refusal: &LoadRefusal, manifest: &Path) -> bool {
    matches!(
        refusal,
        LoadRefusal::LayoutUnsupported { manifest: named, layout: UnsupportedLayout::NamedWorkspace }
            if Path::new(named) == manifest
    )
}

#[test]
fn a_package_naming_its_workspace_is_refused_as_an_unsupported_layout() {
    let fixture = Fixture::new()
        .holding(
            "elsewhere/Cargo.toml",
            "[workspace]\nmembers = [\"../gate\"]\n",
        )
        .package(
            "gate",
            &format!("[package]\nname = \"gate\"\nedition = \"{EDITION}\"\nworkspace = \"../elsewhere\"\n"),
        );

    let refusal = WorkingTree::containing(&fixture.path().join("gate")).expect_err("refused");

    assert!(
        names_its_workspace(&refusal, &fixture.path().join("gate/Cargo.toml")),
        "{refusal}"
    );
}

#[test]
fn an_ancestor_naming_its_workspace_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "elsewhere/Cargo.toml",
            "[workspace]\nmembers = [\"../gate\"]\n",
        )
        .package(
            "gate",
            &format!("[package]\nname = \"gate\"\nedition = \"{EDITION}\"\nworkspace = \"../elsewhere\"\n"),
        )
        .package("gate/macros", &package(&mut seeding, "macros"));

    let refusal =
        WorkingTree::containing(&fixture.path().join("gate/macros")).expect_err("refused");

    assert!(
        names_its_workspace(&refusal, &fixture.path().join("gate/Cargo.toml")),
        "{refusal}"
    );
}

#[test]
fn a_package_its_nearest_workspace_excludes_is_its_own_root() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"gate\"]\nexclude = [\"alone\"]\n",
        )
        .package("gate", &package(&mut seeding, "gate"))
        .package("alone", &package(&mut seeding, "alone"));

    let found = WorkingTree::containing(&fixture.path().join("alone/src")).expect("a root");

    assert_eq!(found.root(), fixture.path().join("alone"));
    assert_eq!(
        found.root(),
        root_cargo_locates_from(&fixture.path().join("alone"))
    );
}

#[test]
fn a_path_climbing_back_into_an_excluded_package_finds_the_package_as_its_root() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"gate\"]\nexclude = [\"alone\"]\n",
        )
        .package("gate", &package(&mut seeding, "gate"))
        .package("alone", &package(&mut seeding, "alone"));

    let found = WorkingTree::containing(&fixture.path().join("alone/src/../src")).expect("a root");

    assert_eq!(found.root(), fixture.path().join("alone"));
}

#[cfg(unix)]
fn an_undecodable_name() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(b"gat\xffe".to_vec())
}

#[cfg(windows)]
fn an_undecodable_name() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&[0x67, 0xD800, 0x65])
}

fn the_root_cargo_locates_from(relative: &str) -> bool {
    let here = std::env::current_dir().expect("a current directory");
    let found = WorkingTree::containing(Path::new(relative)).expect("a root is found");
    found.root() == root_cargo_locates_from(&here.join(relative))
}

#[test]
fn the_current_directory_spelled_as_a_dot_is_held_by_the_root_cargo_locates() {
    assert!(the_root_cargo_locates_from("."));
}

#[test]
fn a_relative_path_that_cancels_out_is_held_by_the_root_cargo_locates() {
    assert!(the_root_cargo_locates_from("src/.."));
}

#[test]
fn a_relative_path_climbing_to_a_sibling_package_is_held_by_the_root_cargo_locates() {
    assert!(the_root_cargo_locates_from("../cargo-names"));
}

#[test]
fn a_package_whose_path_does_not_decode_beneath_a_manifest_declaring_no_workspace_is_its_own_root()
{
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new().package("", &package(&mut seeding, "host"));
    let undecodable = fixture.path().join("parked").join(an_undecodable_name());
    std::fs::create_dir_all(&undecodable).expect("an undecodable directory");
    std::fs::write(
        undecodable.join("Cargo.toml"),
        package(&mut seeding, "gate"),
    )
    .expect("its manifest");

    let found = WorkingTree::containing(&undecodable).expect("a root");

    assert_eq!(found.root(), undecodable);
}

#[test]
fn a_package_whose_path_does_not_decode_beneath_an_excluding_workspace_is_unreadable() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new().holding(
        "Cargo.toml",
        "[workspace]\nmembers = []\nexclude = [\"parked\"]\n",
    );
    let undecodable = fixture.path().join("parked").join(an_undecodable_name());
    std::fs::create_dir_all(&undecodable).expect("an undecodable directory");
    std::fs::write(
        undecodable.join("Cargo.toml"),
        package(&mut seeding, "gate"),
    )
    .expect("its manifest");

    let refusal = WorkingTree::containing(&undecodable).expect_err("an undecodable path");

    assert!(
        matches!(
            refusal,
            LoadRefusal::ManifestUnreadable {
                fault: Fault::NotUtf8,
                ..
            }
        ),
        "{refusal}"
    );
}

#[test]
fn a_package_a_globbing_workspace_excludes_is_its_own_root() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/*\"]\nexclude = [\"tools/parked\"]\n",
        )
        .package("tools/gate", &package(&mut seeding, "gate"))
        .package("tools/parked", &package(&mut seeding, "parked"));

    let found = WorkingTree::containing(&fixture.path().join("tools/parked")).expect("a root");

    assert_eq!(found.root(), fixture.path().join("tools/parked"));
    assert_eq!(
        found.root(),
        root_cargo_locates_from(&fixture.path().join("tools/parked"))
    );
}

#[test]
fn a_package_beneath_a_listed_member_is_held_by_the_workspace_though_an_exclusion_covers_it() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"vendor/gate\"]\nexclude = [\"vendor\"]\n",
        )
        .package(
            "vendor/gate",
            &format!(
                "{}[dependencies]\nmacros = {{ path = \"macros\" }}\n",
                package(&mut seeding, "gate")
            ),
        )
        .package("vendor/gate/macros", &package(&mut seeding, "macros"));

    let found =
        WorkingTree::containing(&fixture.path().join("vendor/gate/macros")).expect("a root");

    assert_eq!(found.root(), fixture.path());
    assert_eq!(
        found.root(),
        root_cargo_locates_from(&fixture.path().join("vendor/gate/macros"))
    );
}

#[test]
fn a_package_beneath_no_workspace_is_its_own_root() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new().package("gate", &package(&mut seeding, "gate"));

    let found = WorkingTree::containing(&fixture.path().join("gate/src")).expect("a root");

    assert_eq!(found.root(), fixture.path().join("gate"));
}

#[test]
fn a_directory_beneath_no_manifest_has_no_workspace_root() {
    let directory = tempfile::tempdir().expect("a directory");

    assert!(matches!(
        WorkingTree::containing(directory.path()),
        Err(LoadRefusal::NoWorkspaceRoot { .. })
    ));
}

fn committed(top: &Path) -> (Repository, git_names::Commit) {
    git_seeding::git(top, &["add", "--all"]);
    git_seeding::git(top, &["commit", "--quiet", "--message", "a workspace"]);
    let head = git_seeding::head_of(top);
    (Repository::open(top).expect("a repository"), head)
}

fn written(top: &Path, path: &str, content: &str) {
    let located = top.join(path);
    std::fs::create_dir_all(located.parent().expect("a parent")).expect("a directory");
    std::fs::write(located, content).expect("a file");
}

#[test]
fn a_workspace_at_a_commit_is_read_from_its_tree_not_the_working_tree() {
    let mut seeding = seeding::seeding!();
    let repository = git_seeding::a_committed_repository(&mut seeding);
    let top = repository.path();
    written(top, "Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n");
    written(top, "tools/gate/Cargo.toml", &package(&mut seeding, "gate"));
    written(top, "tools/gate/src/lib.rs", "");
    let (opened, head) = committed(top);
    written(
        top,
        "tools/ledger/Cargo.toml",
        &package(&mut seeding, "ledger"),
    );
    written(top, "tools/ledger/src/lib.rs", "");
    let tree = opened.tree(&head).expect("it reads").expect("a tree");

    let workspace: Workspace<AtCommit> = Workspace::load(&tree).expect("the commit loads");

    assert_eq!(
        workspace
            .members()
            .map(|member| member.name().to_string())
            .collect::<Vec<_>>(),
        ["gate"]
    );
}

#[test]
fn a_member_directorys_subtree_hash_is_the_tree_id_git_names_for_it() {
    let mut seeding = seeding::seeding!();
    let repository = git_seeding::a_committed_repository(&mut seeding);
    let top = repository.path();
    written(top, "Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n");
    written(top, "tools/gate/Cargo.toml", &package(&mut seeding, "gate"));
    written(top, "tools/gate/src/lib.rs", "");
    let (opened, head) = committed(top);
    let tree = opened.tree(&head).expect("it reads").expect("a tree");
    let workspace: Workspace<AtCommit> = Workspace::load(&tree).expect("the commit loads");
    let gate = workspace.member(&named("gate")).expect("the gate");
    let named_by_git = git_seeding::git(top, &["rev-parse", "HEAD:tools/gate"]);

    assert_eq!(
        workspace.subtree_hash_of(gate.directory()),
        Some(TreeId::try_from(named_by_git.trim()).expect("a tree id"))
    );
}

#[test]
fn the_roots_subtree_hash_is_the_commits_own_tree() {
    let mut seeding = seeding::seeding!();
    let repository = git_seeding::a_committed_repository(&mut seeding);
    let top = repository.path();
    written(top, "Cargo.toml", &package(&mut seeding, "gate"));
    written(top, "src/lib.rs", "");
    let (opened, head) = committed(top);
    let tree = opened.tree(&head).expect("it reads").expect("a tree");
    let workspace: Workspace<AtCommit> = Workspace::load(&tree).expect("the commit loads");
    let named_by_git = git_seeding::git(top, &["rev-parse", "HEAD^{tree}"]);

    assert_eq!(
        workspace.subtree_hash_of(&MemberDirectory::root()),
        Some(TreeId::try_from(named_by_git.trim()).expect("a tree id"))
    );
}
