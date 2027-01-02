use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cargo_names::PackageName;

use crate::MemberDirectory;
use crate::closure::{Kind, Reached, builds_with};
use crate::loading::{Loaded, Outside, load};
use crate::lock::{LOCK, Lock, Locked};
use crate::member::Member;
use crate::refusal::{LoadRefusal, LockRefusal};
use crate::source::{Readable, Source};

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace<S: Source> {
    source: S,
    members: BTreeMap<PackageName, Member>,
    pub(crate) outside: BTreeMap<MemberDirectory, Outside>,
    lock: Option<Vec<u8>>,
}

impl<S: Source> Workspace<S> {
    pub fn load<R: Readable<Source = S>>(source: R) -> Result<Self, LoadRefusal> {
        let files = source.opened()?;
        let Loaded {
            members,
            outside,
            lock,
        } = load(&files)?;
        Ok(Self {
            source: R::source(files),
            members: members
                .into_iter()
                .map(|member| (member.name.clone(), member))
                .collect(),
            outside,
            lock,
        })
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    pub fn members(&self) -> impl Iterator<Item = &Member> {
        self.members.values()
    }

    pub fn member(&self, name: &PackageName) -> Option<&Member> {
        self.members.get(name)
    }

    pub fn owner_of(&self, path: &Path) -> Option<&Member> {
        let path = MemberDirectory::of_relative(path)?;
        self.members
            .values()
            .filter(|member| member.directory.contains(path.as_str()))
            .max_by_key(|member| member.directory.as_str().len())
    }

    pub fn closure<K: Kind>(&self, member: &Member) -> Vec<Reached<'_>> {
        let by_directory: BTreeMap<&MemberDirectory, &Member> = self
            .members
            .values()
            .map(|member| (&member.directory, member))
            .collect();
        let mut reached: BTreeSet<MemberDirectory> = BTreeSet::new();
        let mut pending: Vec<&MemberDirectory> = member
            .dependencies
            .iter()
            .filter(|dependency| K::follows_from_the_member(dependency.kind))
            .filter_map(|dependency| dependency.path.as_ref())
            .collect();
        while let Some(directory) = pending.pop() {
            if directory == &member.directory || !reached.insert(directory.clone()) {
                continue;
            }
            let dependencies = match by_directory.get(directory) {
                Some(found) => found.dependencies.as_slice(),
                None => self
                    .outside
                    .get(directory)
                    .map(|outside| outside.dependencies.as_slice())
                    .unwrap_or_default(),
            };
            pending.extend(
                dependencies
                    .iter()
                    .filter(|dependency| builds_with(dependency.kind))
                    .filter_map(|dependency| dependency.path.as_ref()),
            );
        }
        reached
            .into_iter()
            .map(|directory| match by_directory.get(&directory) {
                Some(found) => Reached::Member(found),
                None => Reached::Outside(directory),
            })
            .collect()
    }

    pub fn inherited_from(&self, reached: &Reached<'_>) -> Option<MemberDirectory> {
        match reached {
            Reached::Member(_) => Some(MemberDirectory::root()),
            Reached::Outside(directory) => self.outside.get(directory)?.inherits_from.clone(),
        }
    }

    pub fn locked(&self) -> Result<Option<Locked<'_, S>>, LockRefusal> {
        let Some(text) = &self.lock else {
            return Ok(None);
        };
        let lock = Lock::parsed(text)?;
        for member in self.members.values() {
            let entries = lock.entries_for(&member.name);
            if entries != 1 {
                return Err(LockRefusal::EntryNotUnique {
                    lock: LOCK.to_owned(),
                    member: member.name.clone(),
                    entries,
                });
            }
        }
        Ok(Some(Locked {
            workspace: self,
            lock,
        }))
    }
}

#[cfg(feature = "at-commit")]
impl Workspace<crate::AtCommit> {
    pub fn subtree_hash_of(&self, directory: &MemberDirectory) -> Option<git_reading::TreeId> {
        self.source.subtrees.get(directory).copied()
    }
}

#[cfg(test)]
pub(crate) mod tests;
