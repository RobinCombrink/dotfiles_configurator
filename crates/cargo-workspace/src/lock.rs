use std::collections::{BTreeMap, BTreeSet};

use cargo_names::PackageName;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::closure::Kind;
use crate::member::Member;
use crate::refusal::LockRefusal;
use crate::source::Source;
use crate::workspace::Workspace;

pub(crate) const LOCK: &str = "Cargo.lock";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct LockedPackage {
    pub name: PackageName,
    pub version: Version,
    pub source: Option<String>,
    pub checksum: Option<String>,
    pub dependencies: BTreeSet<LockedDependency>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct LockedDependency {
    pub name: PackageName,
    pub version: Version,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LockClosure(pub(crate) BTreeSet<LockedPackage>);

impl LockClosure {
    pub fn packages(&self) -> &BTreeSet<LockedPackage> {
        &self.0
    }
}

impl FromIterator<LockedPackage> for LockClosure {
    fn from_iter<P: IntoIterator<Item = LockedPackage>>(packages: P) -> Self {
        Self(packages.into_iter().collect())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lock {
    packages: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: PackageName,
    version: Version,
    source: Option<String>,
    checksum: Option<String>,
    named: Vec<(PackageName, Version, Option<String>)>,
}

impl Lock {
    pub(crate) fn parsed(text: &[u8]) -> Result<Self, LockRefusal> {
        let unparsable = |reason: String| LockRefusal::Unparsable {
            lock: LOCK.to_owned(),
            reason,
        };
        let text = std::str::from_utf8(text).map_err(|error| unparsable(error.to_string()))?;
        every_dependency_has_an_entry(text)?;
        let lockfile: cargo_lock::Lockfile = text
            .parse()
            .map_err(|error: cargo_lock::Error| unparsable(error.to_string()))?;
        let named = |name: &cargo_lock::Name| {
            PackageName::try_from(name.as_str()).map_err(|refusal| unparsable(refusal.to_string()))
        };
        let packages = lockfile
            .packages
            .iter()
            .map(|package| {
                let dependencies = package
                    .dependencies
                    .iter()
                    .map(|dependency| {
                        Ok((
                            named(&dependency.name)?,
                            dependency.version.clone(),
                            dependency.source.as_ref().map(ToString::to_string),
                        ))
                    })
                    .collect::<Result<Vec<_>, LockRefusal>>()?;
                Ok(Entry {
                    name: named(&package.name)?,
                    version: package.version.clone(),
                    source: package.source.as_ref().map(ToString::to_string),
                    checksum: package.checksum.as_ref().map(ToString::to_string),
                    named: dependencies,
                })
            })
            .collect::<Result<Vec<_>, LockRefusal>>()?;
        Ok(Self { packages })
    }

    pub(crate) fn entries_for(&self, member: &PackageName) -> usize {
        self.packages
            .iter()
            .filter(|entry| entry.source.is_none() && entry.name == *member)
            .count()
    }

    fn entry_of_member(&self, member: &PackageName) -> Option<usize> {
        self.packages
            .iter()
            .position(|entry| entry.source.is_none() && entry.name == *member)
    }

    fn resolved(&self, name: &PackageName, version: &Version, source: Option<&str>) -> Vec<usize> {
        let matching: Vec<usize> = self
            .packages
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.name == *name && entry.version == *version)
            .map(|(index, _)| index)
            .collect();
        let exact: Vec<usize> = matching
            .iter()
            .copied()
            .filter(|index| source.is_some() && self.packages[*index].source.as_deref() == source)
            .collect();
        match exact.is_empty() {
            true => matching,
            false => exact,
        }
    }
}

#[derive(Deserialize)]
struct Named {
    #[serde(default, rename = "package")]
    packages: Vec<NamedPackage>,
    root: Option<NamedPackage>,
}

#[derive(Deserialize)]
struct NamedPackage {
    name: String,
    version: String,
    #[serde(default)]
    dependencies: Vec<String>,
}

fn every_dependency_has_an_entry(text: &str) -> Result<(), LockRefusal> {
    let Ok(named) = toml::from_str::<Named>(text) else {
        return Ok(());
    };
    let entries: Vec<&NamedPackage> = named.packages.iter().chain(&named.root).collect();
    let held: BTreeSet<(&str, &str)> = entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.version.as_str()))
        .collect();
    let names: BTreeSet<&str> = held.iter().map(|(name, _)| *name).collect();
    for entry in entries {
        let without_an_entry = entry.dependencies.iter().find(|dependency| {
            let mut parts = dependency.split(' ');
            let name = parts.next().unwrap_or_default();
            match parts.next() {
                Some(version) => !held.contains(&(name, version)),
                None => !names.contains(name),
            }
        });
        if let Some(dependency) = without_an_entry {
            return Err(LockRefusal::DependencyWithoutEntry {
                lock: LOCK.to_owned(),
                package: entry.name.clone(),
                dependency: dependency.clone(),
            });
        }
    }
    Ok(())
}

pub struct Locked<'workspace, S: Source> {
    pub(crate) workspace: &'workspace Workspace<S>,
    pub(crate) lock: Lock,
}

impl<S: Source> Locked<'_, S> {
    pub fn lock_closure<K: Kind>(&self, member: &Member) -> LockClosure {
        let lock = &self.lock;
        let mut reached: BTreeMap<usize, LockedPackage> = BTreeMap::new();
        let mut pending: Vec<usize> = lock.entry_of_member(member.name()).into_iter().collect();
        while let Some(index) = pending.pop() {
            if reached.contains_key(&index) {
                continue;
            }
            let entry = &lock.packages[index];
            let admitted = match &entry.source {
                None => self
                    .workspace
                    .member(&entry.name)
                    .and_then(K::admitted_by_lock_entry),
                Some(_) => None,
            };
            let followed: Vec<&(PackageName, Version, Option<String>)> = entry
                .named
                .iter()
                .filter(|(name, _, _)| {
                    admitted
                        .as_ref()
                        .is_none_or(|admitted| admitted.contains(name))
                })
                .collect();
            let package = LockedPackage {
                name: entry.name.clone(),
                version: entry.version.clone(),
                source: entry.source.clone(),
                checksum: entry.checksum.clone(),
                dependencies: followed
                    .iter()
                    .map(|(name, version, _)| LockedDependency {
                        name: name.clone(),
                        version: version.clone(),
                    })
                    .collect(),
            };
            for (name, version, source) in followed {
                pending.extend(lock.resolved(name, version, source.as_deref()));
            }
            reached.insert(index, package);
        }
        LockClosure(reached.into_values().collect())
    }
}
