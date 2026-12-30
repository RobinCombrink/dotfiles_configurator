use std::num::NonZeroU32;
use std::path::Path;

use git_names::{Commit, RefName, RemoteName, Revision};
use gix::bstr::ByteSlice;
use gix::objs::Kind;
use gix::refs::FullNameRef;
use gix::refs::file::find::NotFound;
use gix::sec::{Trust, trust};
use gix::validate::path::component_is_windows_device;

use crate::entry::{ObjectId, commit_named};
use crate::merge_base::best_merge_base;
use crate::tree::Tree;
use crate::unreadable::{Fault, Reading, Unreadable};

const REFERENCE_STORAGE: &str = "extensions.refStorage";
const FILES: &str = "files";

#[derive(Debug)]
pub struct Repository(gix::Repository);

impl Repository {
    pub fn open(directory: &Path) -> Result<Repository, Unreadable> {
        opened(directory).map(Repository).map_err(
            Reading::Repository {
                holding: directory.to_path_buf(),
            }
            .failed(),
        )
    }

    pub fn resolve(&self, revision: &Revision) -> Result<Option<Commit>, Unreadable> {
        let found = self
            .commit_at(revision)
            .map_err(Reading::Revision(revision.clone()).failed_in(&self.0))?;
        Ok(found.map(|commit| commit_named(commit.id)))
    }

    pub fn reference(&self, reference: &RefName) -> Result<Option<ObjectId>, Unreadable> {
        let target = self
            .target_of(reference.as_str())
            .map_err(Reading::Reference(reference.clone()).failed_in(&self.0))?;
        Ok(target.map(ObjectId))
    }

    pub fn remote_url(&self, remote: &RemoteName) -> Result<Option<String>, Unreadable> {
        let key = format!("remote.{remote}.url");
        self.0
            .config_snapshot()
            .string(key.as_str())
            .map(|written| String::from_utf8(written.into()))
            .transpose()
            .map_err(|error| Reading::RemoteUrl(remote.clone()).failed()(error.into()))
    }

    pub fn merge_base(&self, of: &Commit, and: &Commit) -> Result<Option<Commit>, Unreadable> {
        let base = self.merge_base_held(of, and).map_err(
            Reading::MergeBase {
                of: of.clone(),
                and: and.clone(),
            }
            .failed_in(&self.0),
        )?;
        Ok(base.map(commit_named))
    }

    pub fn tree(&self, commit: &Commit) -> Result<Option<Tree<'_>>, Unreadable> {
        self.tree_of(commit)
            .map_err(Reading::Tree { of: commit.clone() }.failed_in(&self.0))
    }

    fn tree_of(&self, commit: &Commit) -> Result<Option<Tree<'_>>, Fault> {
        let Some(commit) = self.commit_held(commit)? else {
            return Ok(None);
        };
        Ok(Some(Tree(commit.tree()?)))
    }

    fn merge_base_held(&self, of: &Commit, and: &Commit) -> Result<Option<gix::ObjectId>, Fault> {
        let (Some(of), Some(and)) = (self.commit_held(of)?, self.commit_held(and)?) else {
            return Ok(None);
        };
        Ok(best_merge_base(&self.0, of.id, and.id)?)
    }

    fn commit_at(&self, revision: &Revision) -> Result<Option<gix::Commit<'_>>, Fault> {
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

    fn commit_held(&self, commit: &Commit) -> Result<Option<gix::Commit<'_>>, Fault> {
        let named = gix::ObjectId::from_hex(commit.as_str().as_bytes())?;
        match self.0.try_find_object(named)? {
            Some(object) => self.peeled(object),
            None => Ok(None),
        }
    }

    fn commit_named_by(&self, reference: &str) -> Result<Option<gix::Commit<'_>>, Fault> {
        match self.target_of(reference)? {
            Some(target) => self.peeled(self.0.find_object(target)?),
            None => Ok(None),
        }
    }

    fn peeled<'repository>(
        &'repository self,
        mut object: gix::Object<'repository>,
    ) -> Result<Option<gix::Commit<'repository>>, Fault> {
        while object.kind == Kind::Tag {
            let tagged = object.try_to_tag_ref()?.target();
            object = self.0.find_object(tagged)?;
        }
        match object.kind {
            Kind::Commit => Ok(Some(object.try_into_commit()?)),
            Kind::Tree | Kind::Blob | Kind::Tag => Ok(None),
        }
    }

    fn target_of(&self, reference: &str) -> Result<Option<gix::ObjectId>, Fault> {
        let Ok(named) = <&FullNameRef>::try_from(reference) else {
            return Ok(None);
        };
        if opens_a_windows_device(named) {
            return self.packed_target_of(named);
        }
        let Some(mut found) = self.0.try_find_reference(named)? else {
            return Ok(None);
        };
        let followed = found.follow_to_object().map(gix::Id::detach);
        match (followed, found.target().try_name()) {
            (Ok(target), _) => Ok(Some(target)),
            (Err(_), Some(next)) if opens_a_windows_device(next) => self.packed_target_of(next),
            (Err(error), _) if error.downcast_any_ref::<NotFound>().is_some() => Ok(None),
            (Err(error), _) => Err(error.into()),
        }
    }

    fn packed_target_of(&self, reference: &FullNameRef) -> Result<Option<gix::ObjectId>, Fault> {
        let Some(packed) = self.0.refs.cached_packed_buffer()? else {
            return Ok(None);
        };
        Ok(packed.try_find(reference)?.map(|found| found.target()))
    }

    fn ancestor_of(
        &self,
        descendant: &gix::Commit<'_>,
        generations: NonZeroU32,
    ) -> Result<Option<gix::Commit<'_>>, Fault> {
        let mut line = self.0.rev_walk([descendant.id]).first_parent_only().all()?;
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

fn opened(directory: &Path) -> Result<gix::Repository, Fault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "Repository::open is the one place gix opens a repository"
    )]
    let mut opened = gix::ThreadSafeRepository::discover_opts(
        directory,
        gix::discover::upwards::Options::default(),
        trust::Mapping {
            full: gix::open::Options::isolated(),
            reduced: gix::open::Options::isolated(),
        },
    )?
    .to_thread_local();
    opened.refs.prohibit_windows_device_names = cfg!(windows);
    if opened.git_dir_trust() != Trust::Full {
        return Err(Fault::OwnedByAnotherUser);
    }
    let storage = opened.config_snapshot().string(REFERENCE_STORAGE);
    match storage {
        Some(named) if named != FILES => Err(Fault::ReferenceStorage {
            named: named.to_string(),
        }),
        _ => Ok(opened),
    }
}

#[cfg(test)]
mod tests;
