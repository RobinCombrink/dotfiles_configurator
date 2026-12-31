mod comparison;
mod ended;
mod in_process;
mod spawned;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use git_names::{Commit, RefName, Revision};

use crate::{Repository, Unreadable};

pub use comparison::{Comparison, Difference, Disagreement, ReadKind, Verdict};
pub use ended::Ended;
pub use spawned::GitUnanswered;
use spawned::Lineage;

const HELD_NOWHERE: &str = "0000000000000000000000000000000000000000";

type Answers = BTreeMap<Vec<u8>, Vec<u8>>;

#[derive(Debug)]
pub enum NotCompared {
    Repository(Unreadable),
    Git(GitUnanswered),
}

impl fmt::Display for NotCompared {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotCompared::Repository(error) => error.fmt(formatter),
            NotCompared::Git(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for NotCompared {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotCompared::Repository(error) => Some(error),
            NotCompared::Git(error) => Some(error),
        }
    }
}

impl From<Unreadable> for NotCompared {
    fn from(error: Unreadable) -> Self {
        NotCompared::Repository(error)
    }
}

impl From<GitUnanswered> for NotCompared {
    fn from(error: GitUnanswered) -> Self {
        NotCompared::Git(error)
    }
}

pub fn compared(repository: &Path) -> Result<Comparison, NotCompared> {
    Sides {
        read: repository,
        asked: repository,
    }
    .compared()
}

struct Sides<'repository> {
    read: &'repository Path,
    asked: &'repository Path,
}

impl Sides<'_> {
    fn compared(&self) -> Result<Comparison, NotCompared> {
        let mut comparison = self.references()?;
        self.compare_tracked_commits(&mut comparison)?;
        let history = spawned::first_parent_history(self.asked)?;
        self.compare_presences(&history, &mut comparison)?;
        self.compare_shallowness(&mut comparison)?;
        let next = AtomicUsize::new(0);
        let workers = thread::available_parallelism().map_or(1, usize::from);
        let shares = thread::scope(|scope| {
            let sharing: Vec<_> = (0..workers)
                .map(|_| scope.spawn(|| self.share_of(&history, &next)))
                .collect();
            sharing
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked))
                })
                .collect::<Result<Vec<Comparison>, NotCompared>>()
        })?;
        for share in shares {
            comparison.absorb(share);
        }
        Ok(comparison)
    }

    fn references(&self) -> Result<Comparison, NotCompared> {
        let repository = Repository::open(self.read)?;
        let mut comparison = Comparison::default();
        for (reference, object) in spawned::references(self.asked)? {
            comparison.compare(
                ReadKind::Reference,
                reference.to_string(),
                reference_read(&repository, &reference),
                Some(object),
            );
        }
        Ok(comparison)
    }

    fn compare_tracked_commits(&self, comparison: &mut Comparison) -> Result<(), NotCompared> {
        comparison.compare(
            ReadKind::TrackedCommit,
            Revision::Head.to_string(),
            in_process::tracked(&Repository::open(self.read)?),
            spawned::tracked(self.asked)?,
        );
        Ok(())
    }

    fn compare_presences(
        &self,
        history: &[Lineage],
        comparison: &mut Comparison,
    ) -> Result<(), NotCompared> {
        let repository = Repository::open(self.read)?;
        let mut asked: BTreeSet<Commit> = history
            .iter()
            .map(|lineage| lineage.commit.clone())
            .collect();
        asked.insert(Commit::try_from(HELD_NOWHERE).map_err(GitUnanswered::from)?);
        for object in spawned::references(self.asked)?.into_values() {
            asked.insert(spawned::object_named(&object)?);
        }
        if let Some(head) = history.first() {
            asked.extend(spawned::objects_listed(&spawned::listing(
                self.asked,
                &head.commit,
            )?)?);
        }
        for (object, kind) in spawned::kinds(self.asked, asked)? {
            comparison.compare(
                ReadKind::Presence,
                object.to_string(),
                in_process::kind(&repository, &object),
                kind,
            );
        }
        Ok(())
    }

    fn compare_shallowness(&self, comparison: &mut Comparison) -> Result<(), NotCompared> {
        comparison.compare(
            ReadKind::Shallowness,
            "the repository".to_owned(),
            in_process::shallowness(&Repository::open(self.read)?),
            Some(spawned::shallowness(self.asked)?),
        );
        Ok(())
    }

    fn share_of(&self, history: &[Lineage], next: &AtomicUsize) -> Result<Comparison, NotCompared> {
        let shared = self.commits_taken_from(history, next);
        if shared.is_err() {
            next.store(history.len(), Ordering::Relaxed);
        }
        shared
    }

    fn commits_taken_from(
        &self,
        history: &[Lineage],
        next: &AtomicUsize,
    ) -> Result<Comparison, NotCompared> {
        let repository = Repository::open(self.read)?;
        let mut comparison = Comparison::default();
        while let Some(lineage) = history.get(next.fetch_add(1, Ordering::Relaxed)) {
            self.compare_at(&repository, lineage, &mut comparison)?;
            comparison.count_commit();
        }
        Ok(comparison)
    }

    fn compare_at(
        &self,
        repository: &Repository,
        lineage: &Lineage,
        comparison: &mut Comparison,
    ) -> Result<(), GitUnanswered> {
        self.compare_resolutions(repository, &lineage.commit, comparison)?;
        self.compare_merge_bases(repository, lineage, comparison)?;
        self.compare_trees(repository, lineage, comparison)
    }

    fn compare_resolutions(
        &self,
        repository: &Repository,
        commit: &Commit,
        comparison: &mut Comparison,
    ) -> Result<(), GitUnanswered> {
        let itself = Revision::Commit(commit.clone());
        let first_parent = Revision::Ancestor {
            of: Box::new(itself.clone()),
            generations: std::num::NonZeroU32::MIN,
        };
        for revision in [itself, first_parent] {
            comparison.compare(
                ReadKind::RevisionResolution,
                revision.to_string(),
                commit_read(repository.resolve(&revision)),
                spawned::resolution(self.asked, &revision)?.map(name_of),
            );
        }
        Ok(())
    }

    fn compare_merge_bases(
        &self,
        repository: &Repository,
        lineage: &Lineage,
        comparison: &mut Comparison,
    ) -> Result<(), GitUnanswered> {
        let with_previous = lineage
            .parents
            .first()
            .map(|parent| (&lineage.commit, parent));
        for (of, and) in with_previous.into_iter().chain(lineage.merged_pairs()) {
            comparison.compare(
                ReadKind::MergeBase,
                format!("{of} {and}"),
                commit_read(repository.merge_base(of, and)),
                spawned::merge_base(self.asked, of, and)?.map(name_of),
            );
        }
        Ok(())
    }

    fn compare_trees(
        &self,
        repository: &Repository,
        lineage: &Lineage,
        comparison: &mut Comparison,
    ) -> Result<(), GitUnanswered> {
        let commit = &lineage.commit;
        let listing = spawned::listing(self.asked, commit)?;
        comparison.compare_each(
            ReadKind::TreeListing,
            commit.as_str(),
            in_process::listing(repository, commit),
            &listing,
        );
        let mut blobs = spawned::blobs_listed(&listing)?;
        if let Some(parent) = lineage.parents.first() {
            let difference = spawned::difference(self.asked, parent, commit)?;
            comparison.compare_each(
                ReadKind::TreeDiff,
                &format!("{parent} {commit}"),
                in_process::difference(repository, parent, commit),
                &difference,
            );
            blobs.retain(|path, _| difference.contains_key(path));
        }
        for (path, content) in spawned::contents(self.asked, &blobs)? {
            comparison.compare(
                ReadKind::Blob,
                format!("{commit}:{}", path_named(&path)),
                in_process::blob(repository, commit, &path),
                content,
            );
        }
        Ok(())
    }
}

fn reference_read(
    repository: &Repository,
    reference: &RefName,
) -> Result<Option<Vec<u8>>, Disagreement> {
    let object = repository.reference(reference)?;
    Ok(object.map(|object| object.to_string().into_bytes()))
}

fn commit_read(read: Result<Option<Commit>, Unreadable>) -> Result<Option<Vec<u8>>, Disagreement> {
    Ok(read?.map(name_of))
}

fn path_named(path: &[u8]) -> String {
    match std::str::from_utf8(path) {
        Ok(path) => path.to_owned(),
        Err(_) => path.escape_ascii().to_string(),
    }
}

fn tracked_spelled(branch: &RefName, upstream: &RefName, commit: &Commit) -> Vec<u8> {
    format!("{branch} {upstream} {commit}").into_bytes()
}

fn name_of(commit: Commit) -> Vec<u8> {
    commit.as_str().as_bytes().to_vec()
}

#[cfg(test)]
mod tests;
