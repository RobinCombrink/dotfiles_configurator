use std::num::NonZeroU32;
use std::path::Path;

use git_names::{Commit, RefName, Revision};
use gix::objs::Kind;
use gix::refs::FullNameRef;
use gix::refs::file::find::NotFound;

use crate::entry::{ObjectId, commit_named};
use crate::tree::Tree;
use crate::unreadable::{Fault, Reading, Unreadable};

const REFERENCE_STORAGE: &str = "extensions.refStorage";
const FILES: &str = "files";
const HEAD: &str = "HEAD";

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
            .map_err(Reading::Revision(revision.clone()).failed())?;
        Ok(found.map(|commit| commit_named(commit.id)))
    }

    pub fn reference(&self, reference: &RefName) -> Result<Option<ObjectId>, Unreadable> {
        let target = self
            .target_of(reference.as_str())
            .map_err(Reading::Reference(reference.clone()).failed())?;
        Ok(target.map(ObjectId))
    }

    pub fn merge_base(&self, of: &Commit, and: &Commit) -> Result<Option<Commit>, Unreadable> {
        let base = self.best_merge_base(of, and).map_err(
            Reading::MergeBase {
                of: of.clone(),
                and: and.clone(),
            }
            .failed(),
        )?;
        Ok(base.map(commit_named))
    }

    pub fn tree(&self, commit: &Commit) -> Result<Option<Tree<'_>>, Unreadable> {
        self.tree_of(commit)
            .map_err(Reading::Tree { of: commit.clone() }.failed())
    }

    fn tree_of(&self, commit: &Commit) -> Result<Option<Tree<'_>>, Fault> {
        let Some(commit) = self.commit_held(commit)? else {
            return Ok(None);
        };
        Ok(Some(Tree(commit.tree()?)))
    }

    fn best_merge_base(&self, of: &Commit, and: &Commit) -> Result<Option<gix::ObjectId>, Fault> {
        let (Some(of), Some(and)) = (self.commit_held(of)?, self.commit_held(and)?) else {
            return Ok(None);
        };
        Ok(self.0.merge_base(of.id, and.id)?.map(gix::Id::detach))
    }

    fn commit_at(&self, revision: &Revision) -> Result<Option<gix::Commit<'_>>, Fault> {
        match revision {
            Revision::Commit(commit) => self.commit_held(commit),
            Revision::Branch(branch) => self.commit_named_by(branch.local_reference().as_str()),
            Revision::Ref(reference) => self.commit_named_by(reference.as_str()),
            Revision::Head => self.commit_named_by(HEAD),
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
        let Some(mut found) = self.0.try_find_reference(named)? else {
            return Ok(None);
        };
        match found.follow_to_object() {
            Ok(target) => Ok(Some(target.detach())),
            Err(error) if error.downcast_any_ref::<NotFound>().is_some() => Ok(None),
            Err(error) => Err(error.into()),
        }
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

fn opened(directory: &Path) -> Result<gix::Repository, Fault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "Repository::open is the one place gix opens a repository"
    )]
    let opened = gix::ThreadSafeRepository::discover_opts(
        directory,
        gix::discover::upwards::Options::default(),
        gix::sec::trust::Mapping {
            full: gix::open::Options::isolated(),
            reduced: gix::open::Options::isolated(),
        },
    )?
    .to_thread_local();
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
