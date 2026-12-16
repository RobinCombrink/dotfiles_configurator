use std::path::Path;

use tempfile::TempDir;

use crate::{LoadRefusal, WorkingTree, Workspace};

pub struct Fixture {
    root: TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        Self {
            root: tempfile::tempdir().expect("a temporary workspace"),
        }
    }

    pub fn holding(self, path: &str, content: &str) -> Self {
        let located = self.root.path().join(path);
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
        self.root.path()
    }

    pub fn loaded(&self) -> Result<Workspace<WorkingTree>, LoadRefusal> {
        Workspace::load(WorkingTree::at(self.path()))
    }

    pub fn differences_from_cargo_at(&self, root: &str) -> Vec<crate::oracle::Difference> {
        crate::oracle::compare(&self.path().join(root))
            .unwrap_or_else(|unanswered| panic!("cargo or the model did not answer: {unanswered}"))
    }

    pub fn workspace(&self) -> Workspace<WorkingTree> {
        self.loaded()
            .unwrap_or_else(|refusal| panic!("the fixture does not load: {refusal}"))
    }
}

pub fn root_cargo_locates_from(directory: &Path) -> std::path::PathBuf {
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

pub fn package(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
}

pub fn locked(entries: &[(&str, &str, bool, &[&str])]) -> String {
    let mut lock = String::from("version = 4\n");
    for (name, version, registry, dependencies) in entries {
        lock.push_str(&format!(
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"
        ));
        if *registry {
            lock.push_str(
                "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
                 checksum = \"4a5f13b858c8d314ee3e8f639011f7ccefe71f97f96e50151fb991f267928e2c\"\n",
            );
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
