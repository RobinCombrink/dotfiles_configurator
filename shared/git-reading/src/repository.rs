use std::num::NonZeroU32;
use std::path::Path;

use git_names::{Commit, RefName, RemoteName, Revision};
use gix::ThreadSafeRepository;
use gix::bstr::ByteSlice;
use gix::config::file::SectionRef;
use gix::discover::upwards;
use gix::error::Class;
use gix::objs::Kind;
use gix::refs::FullNameRef;
use gix::refs::file::find::NotFound;
use gix::sec::{Trust, trust};
use gix::validate::path::component_is_windows_device;

use crate::ObjectKind;
use crate::entry::{ObjectId, commit_named};
use crate::merge_base::best_merge_base;
use crate::tree::Tree;
use crate::unreadable::{ObjectFault, RemoteUrlFault, RepositoryFault, StoreError, Unreadable};

const REFERENCE_STORAGE: &str = "extensions.refStorage";
const FILES: &str = "files";
const PARTIAL_CLONE: &str = "extensions.partialClone";
const REMOTE: &str = "remote";
const PROMISOR: &str = "promisor";
const PARTIAL_CLONE_FILTER: &str = "partialCloneFilter";

#[derive(Debug)]
pub struct Repository {
    pub(crate) opened: gix::Repository,
    objects: Objects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Objects {
    Whole,
    Partial,
}

pub(crate) enum Peeled<'repository> {
    Commit(gix::Commit<'repository>),
    Other(ObjectKind),
}

impl<'repository> Peeled<'repository> {
    fn commit(self) -> Option<gix::Commit<'repository>> {
        match self {
            Peeled::Commit(commit) => Some(commit),
            Peeled::Other(_) => None,
        }
    }
}

impl Repository {
    pub fn open(directory: &Path) -> Result<Repository, Unreadable> {
        discovered_from(directory)
            .and_then(readable)
            .map_err(|fault| Unreadable::Repository {
                holding: directory.to_path_buf(),
                fault,
            })
    }

    pub fn open_at(directory: &Path) -> Result<Repository, Unreadable> {
        held_at(directory)
            .and_then(readable)
            .map_err(|fault| Unreadable::Repository {
                holding: directory.to_path_buf(),
                fault,
            })
    }

    pub fn git_directory(&self) -> &Path {
        self.opened.git_dir()
    }

    pub fn resolve(&self, revision: &Revision) -> Result<Option<Commit>, Unreadable> {
        let found = self
            .commit_at(revision)
            .map_err(|error| Unreadable::Revision {
                revision: revision.clone(),
                fault: self.met(error),
            })?;
        Ok(found.map(|commit| commit_named(commit.id)))
    }

    pub fn reference(&self, reference: &RefName) -> Result<Option<ObjectId>, Unreadable> {
        let target = self
            .target_of(reference.as_str())
            .map_err(|error| Unreadable::Reference {
                reference: reference.clone(),
                fault: self.met(error),
            })?;
        Ok(target.map(ObjectId))
    }

    pub fn remote_url(&self, remote: &RemoteName) -> Result<Option<String>, Unreadable> {
        let key = format!("remote.{remote}.url");
        self.opened
            .config_snapshot()
            .string(key.as_str())
            .map(|written| String::from_utf8(written.into()))
            .transpose()
            .map_err(|error| Unreadable::RemoteUrl {
                remote: remote.clone(),
                fault: RemoteUrlFault::NotUtf8(error),
            })
    }

    pub fn merge_base(&self, of: &Commit, and: &Commit) -> Result<Option<Commit>, Unreadable> {
        let base = self
            .merge_base_held(of, and)
            .map_err(|error| Unreadable::MergeBase {
                of: of.clone(),
                and: and.clone(),
                fault: self.met(error),
            })?;
        Ok(base.map(commit_named))
    }

    pub fn tree(&self, commit: &Commit) -> Result<Option<Tree<'_>>, Unreadable> {
        self.tree_of(commit).map_err(|error| Unreadable::Tree {
            of: commit.clone(),
            fault: self.met(error),
        })
    }

    pub(crate) fn met<Fault: From<ObjectFault>>(&self, error: gix::Error) -> Fault {
        let missing = names_a_missing_object(&error);
        let error = StoreError::of(error);
        Fault::from(match (self.objects, missing) {
            (Objects::Partial, true) => ObjectFault::NotFetched(error),
            (Objects::Partial, false) | (Objects::Whole, _) => ObjectFault::Store(error),
        })
    }

    fn tree_of(&self, commit: &Commit) -> gix::Result<Option<Tree<'_>>> {
        let Some(commit) = self.commit_held(commit)? else {
            return Ok(None);
        };
        Ok(Some(Tree {
            read: commit.tree()?,
            repository: self,
        }))
    }

    fn merge_base_held(&self, of: &Commit, and: &Commit) -> gix::Result<Option<gix::ObjectId>> {
        let (Some(of), Some(and)) = (self.commit_held(of)?, self.commit_held(and)?) else {
            return Ok(None);
        };
        best_merge_base(&self.opened, of.id, and.id)
    }

    fn commit_at(&self, revision: &Revision) -> gix::Result<Option<gix::Commit<'_>>> {
        match revision {
            Revision::Commit(commit) => self.commit_held(commit),
            Revision::Branch(_) | Revision::Ref(_) | Revision::Head => {
                self.commit_named_by(&revision.to_string())
            }
            Revision::Ancestor { of, generations } => match self.commit_at(of)? {
                Some(descendant) => self.ancestor_of(&descendant, *generations),
                None => Ok(None),
            },
        }
    }

    fn commit_held(&self, commit: &Commit) -> gix::Result<Option<gix::Commit<'_>>> {
        let named = gix::ObjectId::from_hex(commit.as_str().as_bytes())?;
        match self.opened.try_find_object(named)? {
            Some(object) => Ok(self.peeled(object)?.commit()),
            None => Ok(None),
        }
    }

    fn commit_named_by(&self, reference: &str) -> gix::Result<Option<gix::Commit<'_>>> {
        Ok(self.named_by(reference)?.and_then(Peeled::commit))
    }

    pub(crate) fn named_by(&self, reference: &str) -> gix::Result<Option<Peeled<'_>>> {
        match self.target_of(reference)? {
            Some(target) => self.peeled(self.opened.find_object(target)?).map(Some),
            None => Ok(None),
        }
    }

    fn peeled<'repository>(
        &'repository self,
        mut object: gix::Object<'repository>,
    ) -> gix::Result<Peeled<'repository>> {
        loop {
            match object.kind {
                Kind::Tag => {
                    let tagged = object.try_to_tag_ref()?.target();
                    object = self.opened.find_object(tagged)?;
                }
                Kind::Commit => return Ok(Peeled::Commit(object.try_into_commit()?)),
                Kind::Tree => return Ok(Peeled::Other(ObjectKind::Tree)),
                Kind::Blob => return Ok(Peeled::Other(ObjectKind::Blob)),
            }
        }
    }

    fn target_of(&self, reference: &str) -> gix::Result<Option<gix::ObjectId>> {
        let Ok(named) = <&FullNameRef>::try_from(reference) else {
            return Ok(None);
        };
        if opens_a_windows_device(named) {
            return self.packed_target_of(named);
        }
        let Some(mut found) = self.opened.try_find_reference(named)? else {
            return Ok(None);
        };
        let followed = found.follow_to_object().map(gix::Id::detach);
        match (followed, found.target().try_name()) {
            (Ok(target), _) => Ok(Some(target)),
            (Err(_), Some(next)) if opens_a_windows_device(next) => self.packed_target_of(next),
            (Err(error), _) if error.downcast_any_ref::<NotFound>().is_some() => Ok(None),
            (Err(error), _) => Err(error),
        }
    }

    fn packed_target_of(&self, reference: &FullNameRef) -> gix::Result<Option<gix::ObjectId>> {
        let Some(packed) = self.opened.refs.cached_packed_buffer()? else {
            return Ok(None);
        };
        Ok(packed.try_find(reference)?.map(|found| found.target()))
    }

    fn ancestor_of(
        &self,
        descendant: &gix::Commit<'_>,
        generations: NonZeroU32,
    ) -> gix::Result<Option<gix::Commit<'_>>> {
        let mut line = self
            .opened
            .rev_walk([descendant.id])
            .first_parent_only()
            .all()?;
        for _ in 0..generations.get() {
            if line.next().transpose()?.is_none() {
                return Ok(None);
            }
        }
        match line.next().transpose()? {
            Some(ancestor) => Ok(Some(ancestor.object()?)),
            None => Ok(None),
        }
    }
}

fn opens_a_windows_device(reference: &FullNameRef) -> bool {
    cfg!(windows)
        && reference
            .as_bstr()
            .split_str("/")
            .any(|component| component_is_windows_device(component.as_bstr()))
}

fn names_a_missing_object(error: &gix::Error) -> bool {
    error
        .classify()
        .any(|cause| cause.class() == Class::NotFound && cause.io_kind().is_none())
}

fn discovered_from(directory: &Path) -> Result<ThreadSafeRepository, RepositoryFault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "Repository::open is the one place gix discovers a repository"
    )]
    ThreadSafeRepository::discover_opts(
        directory,
        upwards::Options::default(),
        trust::Mapping {
            full: gix::open::Options::isolated(),
            reduced: gix::open::Options::isolated(),
        },
    )
    .map_err(not_opened)
}

fn held_at(directory: &Path) -> Result<ThreadSafeRepository, RepositoryFault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "Repository::open_at is the one place gix opens the repository at a path"
    )]
    ThreadSafeRepository::open_opts(directory, gix::open::Options::isolated())
        .map_err(|error| RepositoryFault::Store(StoreError::of(error)))
}

fn readable(opened: ThreadSafeRepository) -> Result<Repository, RepositoryFault> {
    let mut opened = opened.to_thread_local();
    opened.refs.prohibit_windows_device_names = cfg!(windows);
    if opened.git_dir_trust() != Trust::Full {
        return Err(RepositoryFault::OwnedByAnotherUser);
    }
    let storage = opened.config_snapshot().string(REFERENCE_STORAGE);
    match storage {
        Some(named) if named != FILES => Err(RepositoryFault::ReferenceStorage {
            named: named.to_string(),
        }),
        _ => Ok(Repository {
            objects: objects_held_by(&opened),
            opened,
        }),
    }
}

fn not_opened(error: gix::Error) -> RepositoryFault {
    match error.downcast_any_ref::<upwards::Error>() {
        Some(
            upwards::Error::NoGitRepository { .. }
            | upwards::Error::NoGitRepositoryWithinCeiling { .. }
            | upwards::Error::NoGitRepositoryWithinFs { .. },
        ) => RepositoryFault::Absent(StoreError::of(error)),
        Some(_) | None => RepositoryFault::Store(StoreError::of(error)),
    }
}

fn objects_held_by(repository: &gix::Repository) -> Objects {
    let configured = repository.config_snapshot();
    let configured = configured.plumbing();
    let promises = |remote: SectionRef<'_>| {
        let named = remote.header().subsection_name();
        remote.value(PARTIAL_CLONE_FILTER).is_some()
            || configured
                .boolean_by(REMOTE, named, PROMISOR)
                .is_ok_and(|promisor| promisor == Some(true))
    };
    let partial = configured.string(PARTIAL_CLONE).is_some()
        || configured
            .sections_by_name(REMOTE)
            .is_some_and(|mut remotes| remotes.any(promises));
    match partial {
        true => Objects::Partial,
        false => Objects::Whole,
    }
}

#[cfg(test)]
mod tests;
