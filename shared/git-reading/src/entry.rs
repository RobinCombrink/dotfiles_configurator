use std::fmt;

use git_names::Commit;
use gix::bstr::BString;
use gix::diff::tree::recorder;
use gix::objs::tree::{EntryKind, EntryMode};

use crate::tree_id::TreeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(pub(crate) gix::ObjectId);

impl fmt::Display for ObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Tree(TreeId),
    Blob(ObjectId),
    ExecutableBlob(ObjectId),
    Symlink(ObjectId),
    Commit(Commit),
}

impl Entry {
    pub(crate) fn of(mode: EntryMode, id: gix::ObjectId) -> Entry {
        match mode.kind() {
            EntryKind::Tree => Entry::Tree(TreeId(id)),
            EntryKind::Blob => Entry::Blob(ObjectId(id)),
            EntryKind::BlobExecutable => Entry::ExecutableBlob(ObjectId(id)),
            EntryKind::Link => Entry::Symlink(ObjectId(id)),
            EntryKind::Commit => Entry::Commit(commit_named(id)),
        }
    }
}

pub(crate) fn commit_named(id: gix::ObjectId) -> Commit {
    Commit::try_from(id.to_string()).expect("gix spells a SHA-1 object name as git does")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Added(Entry),
    Removed(Entry),
    Modified { from: Entry, to: Entry },
}

impl Change {
    pub(crate) fn beneath_the_trees(recorded: recorder::Change) -> Option<(BString, Change)> {
        match recorded {
            recorder::Change::Addition {
                entry_mode,
                oid,
                path,
                ..
            } => (!entry_mode.is_tree()).then(|| (path, Change::Added(Entry::of(entry_mode, oid)))),
            recorder::Change::Deletion {
                entry_mode,
                oid,
                path,
                ..
            } => {
                (!entry_mode.is_tree()).then(|| (path, Change::Removed(Entry::of(entry_mode, oid))))
            }
            recorder::Change::Modification {
                previous_entry_mode,
                previous_oid,
                entry_mode,
                oid,
                path,
            } => {
                let from = Entry::of(previous_entry_mode, previous_oid);
                let to = Entry::of(entry_mode, oid);
                (!entry_mode.is_tree() && from != to)
                    .then_some((path, Change::Modified { from, to }))
            }
        }
    }
}
