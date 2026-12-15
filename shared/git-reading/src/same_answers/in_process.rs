use git_names::Commit;

use super::{Answers, Disagreement};
use crate::{Change, Entry, Repository, Tree};

const NO_MODE: &str = "000000";
const NO_OBJECT: &str = "0000000000000000000000000000000000000000";

pub(super) fn listing(repository: &Repository, commit: &Commit) -> Result<Answers, Disagreement> {
    Ok(tree_of(repository, commit)?
        .entries()?
        .into_iter()
        .map(|(path, entry)| {
            let Spelled { mode, kind, object } = spelled(&entry);
            (path, format!("{mode} {kind} {object}").into_bytes())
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
        .map(|(path, change)| (path, change_spelled(&change).into_bytes()))
        .collect())
}

pub(super) fn blob(
    repository: &Repository,
    commit: &Commit,
    path: &str,
) -> Result<Option<Vec<u8>>, Disagreement> {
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

fn spelled(entry: &Entry) -> Spelled {
    let (mode, kind, object) = match entry {
        Entry::Tree(tree) => ("040000", "tree", tree.to_string()),
        Entry::Blob(blob) => ("100644", "blob", blob.to_string()),
        Entry::ExecutableBlob(blob) => ("100755", "blob", blob.to_string()),
        Entry::Symlink(blob) => ("120000", "blob", blob.to_string()),
        Entry::Commit(commit) => ("160000", "commit", commit.as_str().to_owned()),
    };
    Spelled { mode, kind, object }
}

fn change_spelled(change: &Change) -> String {
    let (from, to) = match change {
        Change::Added(to) => (None, Some(to)),
        Change::Removed(from) => (Some(from), None),
        Change::Modified { from, to } => (Some(from), Some(to)),
    };
    let side = |entry: Option<&Entry>| {
        entry
            .map(spelled)
            .map_or((NO_MODE, NO_OBJECT.to_owned()), |entry| {
                (entry.mode, entry.object)
            })
    };
    let ((from_mode, from_object), (to_mode, to_object)) = (side(from), side(to));
    format!("{from_mode} {to_mode} {from_object} {to_object}")
}
