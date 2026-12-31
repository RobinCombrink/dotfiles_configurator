use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use cargo_names::PackageName;
use git_names::Commit;
use git_reading::{Repository, TreeId, Unreadable};

use crate::closure::{Build, Reached};
use crate::lock::{LockClosure, Locked, LockedPackage};
use crate::member::{Binding, Member};
use crate::refusal::{Fault, LoadRefusal};
use crate::{AtCommit, MemberDirectory, Workspace};

const GIT: &str = "git";
const GIT_SOURCE: &str = "git+";
const PINS: [&str; 3] = ["rev", "tag", "branch"];
const WORKSPACE_DEPENDENCY: &str = "workspace.dependencies.";

#[derive(Debug, Clone, PartialEq)]
pub struct Fingerprint {
    pub crate_subtree: TreeId,
    pub workspace_bindings: BTreeMap<MemberDirectory, Binding>,
    pub lock_closure: LockClosure,
    pub pinned_packages: Vec<PinnedPackage>,
    pub dependency_subtrees: BTreeMap<MemberDirectory, TreeId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PinnedPackage {
    pub package: LockedPackage,
    pub built_from: PinnedSource,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PinnedSource {
    Content {
        crate_subtree: TreeId,
        inherited: BTreeMap<MemberDirectory, BTreeMap<String, toml::Value>>,
        dependency_subtrees: BTreeMap<MemberDirectory, TreeId>,
    },
    Commit(Commit),
}

impl Fingerprint {
    pub fn difference_from(&self, other: &Self) -> Option<FingerprintDifference> {
        let crate_differs = self.crate_subtree != other.crate_subtree;
        let dependencies_differ = self.workspace_bindings != other.workspace_bindings
            || self.lock_closure != other.lock_closure
            || self.pinned_packages != other.pinned_packages
            || self.dependency_subtrees != other.dependency_subtrees;

        match (crate_differs, dependencies_differ) {
            (false, false) => None,
            (true, false) => Some(FingerprintDifference::Content),
            (false, true) => Some(FingerprintDifference::Dependencies),
            (true, true) => Some(FingerprintDifference::ContentAndDependencies),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FingerprintDifference {
    Content,
    Dependencies,
    ContentAndDependencies,
}

impl fmt::Display for FingerprintDifference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            FingerprintDifference::Content => "the workspace holds different content for it",
            FingerprintDifference::Dependencies => "its dependencies have changed",
            FingerprintDifference::ContentAndDependencies => {
                "the workspace holds different content for it, and its dependencies have changed"
            }
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PinnedFault<E> {
    #[error("{0}")]
    Unfound(#[source] E),
    #[error("{}: {error}", repository.display())]
    Unreadable {
        repository: PathBuf,
        #[source]
        error: Unreadable,
    },
}

type Loaded<E> = Result<Option<Workspace<AtCommit>>, PinnedFault<E>>;

pub struct PinnedRepositories<Read, E = Unreadable> {
    read: Read,
    loaded: RefCell<BTreeMap<Commit, Loaded<E>>>,
}

impl<E, Read: Fn(&Commit) -> Result<Option<Repository>, E>> PinnedRepositories<Read, E> {
    pub fn read_by(read: Read) -> Self {
        Self {
            read,
            loaded: RefCell::default(),
        }
    }

    pub fn into_faults(self) -> impl Iterator<Item = (Commit, PinnedFault<E>)> {
        self.loaded
            .into_inner()
            .into_iter()
            .filter_map(|(commit, loaded)| Some((commit, loaded.err()?)))
    }

    fn source_of(&self, package: &PackageName, commit: &Commit) -> PinnedSource {
        let mut loaded = self.loaded.borrow_mut();
        let workspace = loaded
            .entry(commit.clone())
            .or_insert_with(|| self.workspace_at(commit));
        let held = match workspace {
            Ok(Some(workspace)) => workspace
                .member(package)
                .map(|member| (&*workspace, member)),
            Ok(None) | Err(_) => None,
        };
        let Some((workspace, member)) = held else {
            return PinnedSource::Commit(commit.clone());
        };
        let built = BuiltFrom::of(workspace, member);
        PinnedSource::Content {
            crate_subtree: built.crate_subtree,
            inherited: built
                .workspace_bindings
                .into_iter()
                .map(|(directory, binding)| (directory, binding.inherited))
                .collect(),
            dependency_subtrees: built.dependency_subtrees,
        }
    }

    fn workspace_at(&self, commit: &Commit) -> Loaded<E> {
        let Some(repository) = (self.read)(commit).map_err(PinnedFault::Unfound)? else {
            return Ok(None);
        };
        let unreadable = |error| PinnedFault::Unreadable {
            repository: repository.git_directory().to_path_buf(),
            error,
        };
        let Some(tree) = repository.tree(commit).map_err(unreadable)? else {
            return Ok(None);
        };
        match Workspace::load(&tree) {
            Ok(workspace) => Ok(Some(workspace)),
            Err(LoadRefusal::ManifestUnreadable {
                fault: Fault::Git(error),
                ..
            }) => Err(unreadable(error)),
            Err(_) => Ok(None),
        }
    }
}

impl Locked<'_, AtCommit> {
    pub fn fingerprint_of<E, Read: Fn(&Commit) -> Result<Option<Repository>, E>>(
        &self,
        member: &Member,
        pinned: &PinnedRepositories<Read, E>,
    ) -> Fingerprint {
        let built = BuiltFrom::of(self.workspace, member);
        let mut locked = Vec::new();
        let mut pinned_packages = Vec::new();
        for package in self.lock_closure::<Build>(member).0 {
            match pin_of(&package) {
                None => locked.push(package),
                Some((repository, commit)) => pinned_packages.push(PinnedPackage {
                    built_from: pinned.source_of(&package.name, &commit),
                    package: LockedPackage {
                        source: Some(repository),
                        ..package
                    },
                }),
            }
        }
        pinned_packages.sort_by_cached_key(|pinned| {
            (pinned.package.clone(), format!("{:?}", pinned.built_from))
        });
        Fingerprint {
            crate_subtree: built.crate_subtree,
            workspace_bindings: built.workspace_bindings,
            lock_closure: locked.into_iter().collect(),
            pinned_packages,
            dependency_subtrees: built.dependency_subtrees,
        }
    }
}

struct BuiltFrom {
    crate_subtree: TreeId,
    workspace_bindings: BTreeMap<MemberDirectory, Binding>,
    dependency_subtrees: BTreeMap<MemberDirectory, TreeId>,
}

impl BuiltFrom {
    fn of(workspace: &Workspace<AtCommit>, member: &Member) -> Self {
        let subtrees = &workspace.source().subtrees;
        let mut workspace_bindings =
            BTreeMap::from([(member.directory.clone(), without_pins(&member.binding))]);
        let mut dependency_subtrees = BTreeMap::new();
        for reached in workspace.closure::<Build>(member) {
            let directory = reached.directory();
            let binding = match &reached {
                Reached::Member(member) => &member.binding,
                Reached::Outside(directory) => &workspace.outside[directory].binding,
            };
            workspace_bindings.insert(directory.clone(), without_pins(binding));
            dependency_subtrees.insert(directory.clone(), subtrees[directory]);
        }
        Self {
            crate_subtree: subtrees[&member.directory],
            workspace_bindings,
            dependency_subtrees,
        }
    }
}

fn pin_of(package: &LockedPackage) -> Option<(String, Commit)> {
    let source = package.source.as_deref()?;
    if !source.starts_with(GIT_SOURCE) {
        return None;
    }
    let (address, commit) = source.rsplit_once('#')?;
    let commit = Commit::try_from(commit).ok()?;
    let repository = address
        .split_once('?')
        .map_or(address, |(repository, _)| repository);
    Some((repository.to_owned(), commit))
}

fn without_pins(binding: &Binding) -> Binding {
    let mut binding = binding.clone();
    for (key, held) in &mut binding.inherited {
        if key.starts_with(WORKSPACE_DEPENDENCY) {
            unpin(held);
        }
    }
    if let Some(patch) = &mut binding.patch {
        held_in(patch).flat_map(held_in).for_each(unpin);
    }
    if let Some(replace) = &mut binding.replace {
        held_in(replace).for_each(unpin);
    }
    binding
}

fn held_in(table: &mut toml::Value) -> impl Iterator<Item = &mut toml::Value> {
    table
        .as_table_mut()
        .into_iter()
        .flat_map(|table| table.iter_mut().map(|(_, held)| held))
}

fn unpin(dependency: &mut toml::Value) {
    let Some(dependency) = dependency.as_table_mut() else {
        return;
    };
    if dependency.contains_key(GIT) {
        for pin in PINS {
            dependency.remove(pin);
        }
    }
}

#[cfg(test)]
mod tests;
