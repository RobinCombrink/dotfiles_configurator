use git_names::Commit;
use gix::hash::Kind;

use super::{Answers, Disagreement, tracked_spelled};
use crate::{Change, Entry, Presence, Repository, Tracking, Tree};

const NO_MODE: &str = "000000";

pub(super) fn tracked(repository: &Repository) -> Result<Option<Vec<u8>>, Disagreement> {
    Ok(match repository.tracked_commit()? {
        Tracking::Tracked {
            branch,
            upstream,
            commit,
        } => Some(tracked_spelled(
            &branch.local_reference(),
            &upstream,
            &commit,
        )),
        Tracking::Untracked(_) => None,
    })
}

pub(super) fn kind(
    repository: &Repository,
    object: &Commit,
) -> Result<Option<Vec<u8>>, Disagreement> {
    Ok(match repository.presence(object)? {
        Presence::Present => Some(b"commit".to_vec()),
        Presence::NotACommit { kind } => Some(kind.to_string().into_bytes()),
        Presence::Absent => None,
    })
}

pub(super) fn shallowness(repository: &Repository) -> Result<Option<Vec<u8>>, Disagreement> {
    Ok(Some(repository.is_shallow()?.to_string().into_bytes()))
}

pub(super) fn listing(repository: &Repository, commit: &Commit) -> Result<Answers, Disagreement> {
    Ok(tree_of(repository, commit)?
        .entries()?
        .into_iter()
        .map(|(path, entry)| {
            let Spelled { mode, kind, object } = Spelled::from(&entry);
            let listed = format!("{mode} {kind} {object}");
            (path.into_bytes(), listed.into_bytes())
        })
        .collect())
}

pub(super) fn difference(
    repository: &Repository,
    from: &Commit,
    to: &Commit,
) -> Result<Answers, Disagreement> {
    Ok(tree_of(repository, from)?
        .diff(&tree_of(repository, to)?)?
        .into_iter()
        .map(|(path, change)| (path.into_bytes(), change_spelled(&change).into_bytes()))
        .collect())
}

pub(super) fn blob(
    repository: &Repository,
    commit: &Commit,
    path: &[u8],
) -> Result<Option<Vec<u8>>, Disagreement> {
    let path = std::str::from_utf8(path).map_err(Disagreement::PathNotUtf8)?;
    Ok(tree_of(repository, commit)?.blob(path)?)
}

fn tree_of<'repository>(
    repository: &'repository Repository,
    commit: &Commit,
) -> Result<Tree<'repository>, Disagreement> {
    repository
        .tree(commit)?
        .ok_or_else(|| Disagreement::TreeAbsent { of: commit.clone() })
}

struct Spelled {
    mode: &'static str,
    kind: &'static str,
    object: String,
}

impl From<&Entry> for Spelled {
    fn from(entry: &Entry) -> Self {
        let (mode, kind, object) = match entry {
            Entry::Tree(tree) => ("040000", "tree", tree.to_string()),
            Entry::Blob(blob) => ("100644", "blob", blob.to_string()),
            Entry::ExecutableBlob(blob) => ("100755", "blob", blob.to_string()),
            Entry::Symlink(blob) => ("120000", "blob", blob.to_string()),
            Entry::Commit(commit) => ("160000", "commit", commit.as_str().to_owned()),
        };
        Spelled { mode, kind, object }
    }
}

fn change_spelled(change: &Change) -> String {
    let (from, to) = match change {
        Change::Added(to) => (None, Some(to)),
        Change::Removed(from) => (Some(from), None),
        Change::Modified { from, to } => (Some(from), Some(to)),
    };
    let side = |entry: Option<&Entry>| match entry.map(Spelled::from) {
        Some(Spelled { mode, object, .. }) => (mode, object),
        None => (NO_MODE, gix::ObjectId::null(Kind::Sha1).to_string()),
    };
    let ((from_mode, from_object), (to_mode, to_object)) = (side(from), side(to));
    format!("{from_mode} {to_mode} {from_object} {to_object}")
}
