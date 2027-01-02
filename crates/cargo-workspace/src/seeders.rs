use std::path::{Path, PathBuf};

use seeding::Seeding;
use seeding::rand::RngExt;
use tempfile::TempDir;

use crate::{EDITION, LoadRefusal, WorkingTree, Workspace};

mod committed;

pub use committed::{Committed, Lost, unreadable};

pub type Written = fn(&mut Seeding) -> Fixture;

pub struct Fixture {
    directory: TempDir,
    root: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().expect("a temporary workspace");
        let root = directory.path().to_path_buf();
        Self { directory, root }
    }

    pub fn rooted_at(self, root: &str) -> Self {
        Self {
            root: self.directory.path().join(root),
            ..self
        }
    }

    pub fn holding(self, path: &str, content: &str) -> Self {
        let located = self.directory.path().join(path);
        std::fs::create_dir_all(located.parent().expect("a parent")).expect("a directory");
        std::fs::write(located, content).expect("a file");
        self
    }

    pub fn package(self, directory: &str, manifest: &str) -> Self {
        let prefix = match directory {
            "" => String::new(),
            nested => format!("{nested}/"),
        };
        self.holding(&format!("{prefix}Cargo.toml"), manifest)
            .holding(&format!("{prefix}src/lib.rs"), "")
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    #[track_caller]
    pub fn root_manifest(&self) -> String {
        std::fs::read_to_string(self.path().join("Cargo.toml")).expect("a manifest at the root")
    }

    #[track_caller]
    pub fn member_directories(&self) -> Vec<String> {
        self.workspace()
            .members()
            .map(|member| member.directory().as_str().to_owned())
            .collect()
    }

    pub fn loaded(&self) -> Result<Workspace<WorkingTree>, LoadRefusal> {
        Workspace::load(WorkingTree::at(self.path()))
    }

    pub fn differences_from_cargo(&self) -> Vec<crate::oracle::Difference> {
        crate::oracle::compare(self.path())
            .unwrap_or_else(|unanswered| panic!("cargo or the model did not answer: {unanswered}"))
    }

    pub fn refused_as_unparsable(&self) -> bool {
        matches!(
            self.loaded(),
            Err(LoadRefusal::ManifestUnparsable { manifest, .. }) if manifest == "Cargo.toml"
        )
    }

    #[track_caller]
    pub fn workspace(&self) -> Workspace<WorkingTree> {
        self.loaded()
            .unwrap_or_else(|refusal| panic!("the fixture does not load: {refusal}"))
    }
}

pub fn root_cargo_locates_from(directory: &Path) -> PathBuf {
    let mut asking = child_answer::git_environment::unredirected("cargo");
    asking
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(directory);
    let answered = child_answer::ask(&mut asking)
        .expect("cargo runs")
        .required()
        .expect("cargo locates a workspace");
    Path::new(answered.said().expect("cargo answers in text").trim())
        .parent()
        .expect("a manifest lies in a directory")
        .to_path_buf()
}

pub fn named(name: &str) -> cargo_names::PackageName {
    cargo_names::PackageName::try_from(name).expect("a package name")
}

pub fn package(seeding: &mut Seeding, name: &str) -> String {
    format!(
        "[package]\nname = \"{name}\"\nversion = \"{}\"\nedition = \"{EDITION}\"\n",
        a_version(seeding)
    )
}

pub fn package_with(seeding: &mut Seeding, name: &str, rest: &str) -> String {
    format!("{}{rest}", package(seeding, name))
}

fn a_version(seeding: &mut Seeding) -> String {
    format!(
        "{}.{}.{}",
        seeding.random_range(0..10_u8),
        seeding.random_range(0..30_u8),
        seeding.random_range(0..60_u8)
    )
}

fn a_checksum(seeding: &mut Seeding) -> String {
    (0..64)
        .map(|_| char::from_digit(seeding.random_range(0..16), 16).expect("a hex digit"))
        .collect()
}

pub fn locked(seeding: &mut Seeding, entries: &[(&str, &str, bool, &[&str])]) -> String {
    let mut lock = String::from("version = 4\n");
    for (name, version, registry, dependencies) in entries {
        lock.push_str(&format!(
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"
        ));
        if *registry {
            lock.push_str(&format!(
                "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
                 checksum = \"{}\"\n",
                a_checksum(seeding)
            ));
        }
        if !dependencies.is_empty() {
            lock.push_str("dependencies = [\n");
            for dependency in *dependencies {
                lock.push_str(&format!(" \"{dependency}\",\n"));
            }
            lock.push_str("]\n");
        }
    }
    lock
}
