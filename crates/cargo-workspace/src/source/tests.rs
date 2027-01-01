use std::ffi::OsString;
use std::path::Path;

use git_reading::{Repository, TreeId};
use seeding::Seeding;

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

#[track_caller]
fn stage_undecodable(top: &Path, path: &[u8], held_at: &str) {
    let blob = git_seeding::git(top, &["rev-parse", &format!(":{held_at}")]);
    let mut listing = format!("100644 {blob}\t").into_bytes();
    listing.extend_from_slice(path);
    listing.push(0);
    child_answer::ask_feeding(
        child_answer::git_environment::git_command()
            .arg("-C")
            .arg(top)
            .args(["update-index", "-z", "--index-info"]),
        &listing,
    )
    .expect("git is on PATH")
    .required()
    .expect("git stages the path");
}

fn loaded_holding_undecodable(
    seeding: &mut Seeding,
    path: &[u8],
    held_at: &str,
) -> Result<Vec<String>, LoadRefusal> {
    let repository = git_seeding::a_committed_repository(seeding);
    let top = repository.path();
    written(top, "Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n");
    written(top, "tools/gate/Cargo.toml", &package(seeding, "gate"));
    written(top, "tools/gate/src/bin/sweep.rs", "fn main() {}\n");
    git_seeding::git(top, &["add", "--all"]);
    stage_undecodable(top, path, held_at);
    git_seeding::git(top, &["commit", "--quiet", "--message", "a workspace"]);
    let opened = Repository::open(top).expect("a repository");
    let tree = opened
        .tree(&git_seeding::head_of(top))
        .expect("it reads")
        .expect("a tree");

    Workspace::load(&tree).map(|workspace| {
        workspace
            .members()
            .flat_map(|member| member.binaries())
            .map(|binary| binary.to_string())
            .collect()
    })
}

#[test]
fn a_commit_holding_a_name_that_does_not_decode_loads_where_no_crate_needs_it() {
    let mut seeding = seeding::seeding!();
    let unneeded: [&[u8]; 4] = [
        b"docs/caf\xe9.txt",
        b"caf\xe9/Cargo.toml",
        b"tools/caf\xe9/notes.txt",
        b"tools/gate/src/bin/caf\xe9.rs",
    ];

    let binaries = unneeded.map(|path| {
        loaded_holding_undecodable(&mut seeding, path, "tools/gate/src/bin/sweep.rs")
            .unwrap_or_else(|refusal| panic!("{}: {refusal}", path.escape_ascii()))
    });

    assert_eq!(binaries, [(); 4].map(|()| vec!["sweep".to_owned()]));
}

#[test]
fn a_crate_directory_under_a_member_glob_at_a_commit_whose_name_does_not_decode_is_unreadable() {
    let refusal = loaded_holding_undecodable(
        &mut seeding::seeding!(),
        b"tools/caf\xe9/Cargo.toml",
        "tools/gate/Cargo.toml",
    )
    .expect_err("the crate has no name to list");

    let LoadRefusal::ManifestUnreadable {
        manifest,
        fault: Fault::NotUtf8,
    } = &refusal
    else {
        panic!("expected the crate directory to be refused, got {refusal:?}");
    };
    assert_eq!(manifest, "tools/caf\u{fffd}/Cargo.toml");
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
