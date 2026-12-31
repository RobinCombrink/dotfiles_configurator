use std::path::{Path, PathBuf};

use build_stamp::{UNRECORDED, Unstampable, directives};
use cargo_workspace::{EDITION, LoadRefusal, UnsupportedLayout};
use git_names::Commit;
use git_seeding::{a_commit, a_repository, git, word};
use seeding::Seeding;
use tempfile::TempDir;

struct AWorkspace {
    checkout: TempDir,
    root_manifest: String,
    member: String,
    reached: String,
    unrelated: String,
}

impl AWorkspace {
    fn path(&self) -> &Path {
        self.checkout.path()
    }

    fn member_directory(&self) -> PathBuf {
        self.path().join(&self.member)
    }
}

fn a_manifest(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nedition = \"{EDITION}\"\n{rest}")
}

fn written(top_level: &Path, relative: &str, contents: &str) {
    let path = top_level.join(relative);
    std::fs::create_dir_all(path.parent().expect("a file inside a directory"))
        .expect("the file's directory");
    std::fs::write(path, contents).expect("a written file");
}

fn a_workspace(seeding: &mut Seeding) -> AWorkspace {
    let checkout = a_repository(seeding);
    let member = format!("crates/member-{}", word(seeding));
    let reached = format!("crates/reached-{}", word(seeding));
    let unrelated = format!("crates/unrelated-{}", word(seeding));
    let root_manifest = format!(
        "[workspace]\nmembers = [\"{member}\", \"{reached}\", \"{unrelated}\"]\n\n\
         [workspace.dependencies]\nreached = {{ path = \"{reached}\" }}\n"
    );
    written(checkout.path(), "Cargo.toml", &root_manifest);
    written(
        checkout.path(),
        "Cargo.lock",
        &format!("{}# {}\n", locking(&PACKAGES), word(seeding)),
    );
    written(
        checkout.path(),
        &format!("{member}/Cargo.toml"),
        &a_manifest("member", "\n[dependencies]\nreached.workspace = true\n"),
    );
    written(
        checkout.path(),
        &format!("{reached}/Cargo.toml"),
        &a_manifest("reached", ""),
    );
    written(
        checkout.path(),
        &format!("{unrelated}/Cargo.toml"),
        &a_manifest("unrelated", ""),
    );
    for package in [&member, &reached, &unrelated] {
        written(checkout.path(), &format!("{package}/src/lib.rs"), "");
    }
    AWorkspace {
        checkout,
        root_manifest,
        member,
        reached,
        unrelated,
    }
}

const PACKAGES: [&str; 3] = ["member", "reached", "unrelated"];

fn locking(members: &[&str]) -> String {
    members
        .iter()
        .fold("version = 4\n".to_owned(), |lock, member| {
            format!("{lock}\n[[package]]\nname = \"{member}\"\nversion = \"0.0.0\"\n")
        })
}

fn a_committed_workspace(seeding: &mut Seeding) -> (AWorkspace, Commit) {
    let workspace = a_workspace(seeding);
    git(workspace.path(), &["add", "--all"]);
    let committed = a_commit(seeding).made_in(workspace.path());
    (workspace, committed)
}

fn stamp_of(workspace: &AWorkspace) -> String {
    directives(&workspace.member_directory())
        .expect("a workspace git answers for")
        .stamp
}

fn canonical(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut canonical: Vec<PathBuf> = paths
        .iter()
        .map(|path| std::fs::canonicalize(path).expect("a watched path that exists"))
        .collect();
    canonical.sort();
    canonical
}

#[test]
fn a_crate_is_stamped_with_the_newest_commit_that_touched_its_closure() {
    let mut seeding = seeding::seeding!();
    let (workspace, committed) = a_committed_workspace(&mut seeding);

    assert_eq!(stamp_of(&workspace), committed.to_string());
}

#[test]
fn a_commit_touching_nothing_in_the_closure_leaves_the_stamp_where_it_was() {
    let mut seeding = seeding::seeding!();
    let (workspace, committed) = a_committed_workspace(&mut seeding);
    a_commit(&mut seeding)
        .touching(&format!("{}/src/lib.rs", workspace.unrelated))
        .made_in(workspace.path());
    a_commit(&mut seeding).empty().made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), committed.to_string());
}

#[test]
fn a_commit_touching_the_crate_itself_moves_the_stamp() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let touched = a_commit(&mut seeding)
        .touching(&format!("{}/src/lib.rs", workspace.member))
        .made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), touched.to_string());
}

#[test]
fn a_commit_touching_a_path_dependency_the_crate_reaches_moves_the_stamp() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let touched = a_commit(&mut seeding)
        .touching(&format!("{}/src/lib.rs", workspace.reached))
        .made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), touched.to_string());
}

#[test]
fn a_commit_touching_the_lock_moves_the_stamp() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let touched = a_commit(&mut seeding)
        .holding(
            "Cargo.lock",
            &format!("{}# {}\n", locking(&PACKAGES), word(&mut seeding)),
        )
        .made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), touched.to_string());
}

#[test]
fn a_commit_touching_the_workspace_manifest_moves_the_stamp() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let rewritten = format!(
        "{}\n[workspace.metadata]\nstamped = \"{}\"\n",
        workspace.root_manifest,
        word(&mut seeding)
    );
    let touched = a_commit(&mut seeding)
        .holding("Cargo.toml", &rewritten)
        .made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), touched.to_string());
}

#[test]
fn a_commit_touching_the_manifest_an_outside_package_inherits_from_moves_the_stamp() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let vendored = format!("vendored-{}", word(&mut seeding));
    let vendored_manifest = |requirement: &str| {
        format!(
            "[workspace]\nmembers = [\"inner\"]\n\n\
             [workspace.dependencies]\nitoa = \"{requirement}\"\n"
        )
    };
    let excluding = workspace.root_manifest.replacen(
        "[workspace]\n",
        &format!("[workspace]\nexclude = [\"{vendored}\"]\n"),
        1,
    );
    let depending = a_manifest(
        "member",
        &format!("\n[dependencies]\ninner = {{ path = \"../../{vendored}/inner\" }}\n"),
    );
    let inheriting = a_manifest("inner", "\n[dependencies]\nitoa.workspace = true\n");
    for (path, contents) in [
        ("Cargo.toml".to_owned(), excluding),
        (format!("{}/Cargo.toml", workspace.member), depending),
        (format!("{vendored}/Cargo.toml"), vendored_manifest("1")),
        (format!("{vendored}/inner/Cargo.toml"), inheriting),
        (format!("{vendored}/inner/src/lib.rs"), String::new()),
    ] {
        written(workspace.path(), &path, &contents);
    }
    git(workspace.path(), &["add", "--all"]);
    a_commit(&mut seeding).empty().made_in(workspace.path());
    let touched = a_commit(&mut seeding)
        .holding(&format!("{vendored}/Cargo.toml"), &vendored_manifest("1.0"))
        .made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), touched.to_string());
}

#[test]
fn a_crate_is_watched_at_its_closure_the_lock_and_the_workspace_manifest() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);

    let directives =
        directives(&workspace.member_directory()).expect("a workspace git answers for");

    assert_eq!(
        canonical(&directives.watched),
        canonical(&[
            workspace.path().join("Cargo.lock"),
            workspace.path().join("Cargo.toml"),
            workspace.path().join(&workspace.member),
            workspace.path().join(&workspace.reached),
        ])
    );
}

#[test]
fn a_workspace_no_commit_has_touched_yet_is_stamped_unrecorded() {
    let mut seeding = seeding::seeding!();
    let workspace = a_workspace(&mut seeding);
    a_commit(&mut seeding).made_in(workspace.path());

    assert_eq!(stamp_of(&workspace), UNRECORDED);
}

#[test]
fn a_workspace_in_a_repository_with_no_commit_yet_is_stamped_unrecorded() {
    let mut seeding = seeding::seeding!();
    let workspace = a_workspace(&mut seeding);

    assert_eq!(stamp_of(&workspace), UNRECORDED);
}

#[test]
fn a_closure_reaching_a_crate_with_no_manifest_fails_naming_that_manifest() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let absent = format!("absent-{}", word(&mut seeding));
    written(
        workspace.path(),
        &format!("{}/Cargo.toml", workspace.member),
        &a_manifest(
            "member",
            &format!("\n[dependencies]\nabsent = {{ path = \"{absent}\" }}\n"),
        ),
    );

    let refusal = directives(&workspace.member_directory())
        .expect_err("a closure that cannot be derived fails the build");

    let Unstampable::Unloaded(LoadRefusal::DependencyMissing { directory, .. }) = &refusal else {
        panic!("an absent manifest in the closure was refused as {refusal:?}");
    };
    assert_eq!(directory.as_str(), format!("{}/{absent}", workspace.member));
}

#[test]
fn a_closure_reaching_a_manifest_that_does_not_parse_fails_naming_that_manifest() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    written(
        workspace.path(),
        &format!("{}/Cargo.toml", workspace.reached),
        &format!("[package\nname = \"{}\"\n", word(&mut seeding)),
    );

    let refusal = directives(&workspace.member_directory())
        .expect_err("a closure that cannot be derived fails the build");

    let Unstampable::Unloaded(LoadRefusal::ManifestUnparsable { manifest, .. }) = &refusal else {
        panic!("an unparsable manifest in the closure was refused as {refusal:?}");
    };
    assert_eq!(manifest, &format!("{}/Cargo.toml", workspace.reached));
}

#[test]
fn a_repository_with_no_workspace_manifest_fails_naming_where_it_looked() {
    let mut seeding = seeding::seeding!();
    let checkout = a_repository(&mut seeding);
    a_commit(&mut seeding).made_in(checkout.path());

    let refusal = directives(checkout.path()).expect_err("no workspace manifest fails the build");

    let Unstampable::Unloaded(LoadRefusal::NoWorkspaceRoot { directory }) = &refusal else {
        panic!("an absent workspace manifest was refused as {refusal:?}");
    };
    assert_eq!(directory, checkout.path());
}

#[test]
fn a_directory_under_no_repository_is_stamped_unrecorded_rather_than_failing_the_build() {
    let outside = tempfile::tempdir().expect("a directory under no repository");

    let directives = directives(outside.path()).expect("no repository is no failure");

    assert_eq!(directives.stamp, UNRECORDED);
}

#[test]
fn a_directory_under_no_repository_leaves_nothing_to_watch() {
    let outside = tempfile::tempdir().expect("a directory under no repository");

    let directives = directives(outside.path()).expect("no repository is no failure");

    assert_eq!(directives.watched, Vec::<PathBuf>::new());
}

#[test]
fn a_crate_naming_its_workspace_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    a_commit(&mut seeding)
        .holding(
            &format!("{}/Cargo.toml", workspace.member),
            &a_manifest(
                "member",
                "workspace = \"../..\"\n\n\
             [dependencies]\nreached.workspace = true\n",
            ),
        )
        .made_in(workspace.path());

    let refusal = directives(&workspace.member_directory()).expect_err("an unsupported layout");

    let Unstampable::Unloaded(LoadRefusal::LayoutUnsupported { manifest, layout }) = &refusal
    else {
        panic!("a crate naming its workspace was refused as {refusal:?}");
    };
    assert_eq!(*layout, UnsupportedLayout::NamedWorkspace);
    assert_eq!(
        Path::new(manifest),
        workspace.path().join(&workspace.member).join("Cargo.toml")
    );
}

#[test]
fn a_crate_its_workspace_excludes_is_stamped_from_its_own_closure() {
    let mut seeding = seeding::seeding!();
    let (workspace, _) = a_committed_workspace(&mut seeding);
    let parked = format!("parked-{}", word(&mut seeding));
    a_commit(&mut seeding)
        .holding(
            "Cargo.toml",
            &workspace.root_manifest.replacen(
                "[workspace]\n",
                &format!("[workspace]\nexclude = [\"{parked}\"]\n"),
                1,
            ),
        )
        .made_in(workspace.path());
    a_commit(&mut seeding)
        .holding(&format!("{parked}/Cargo.toml"), &a_manifest("parked", ""))
        .made_in(workspace.path());
    let touched = a_commit(&mut seeding)
        .touching(&format!("{parked}/src/lib.rs"))
        .made_in(workspace.path());
    a_commit(&mut seeding)
        .touching(&format!("{}/src/lib.rs", workspace.member))
        .made_in(workspace.path());

    let stamped = directives(&workspace.path().join(&parked))
        .expect("an excluded crate is its own workspace")
        .stamp;

    assert_eq!(stamped, touched.to_string());
}
