use std::fmt;

use git_names::Commit;
use gix::bstr::BString;
use gix::diff::tree::recorder;
use gix::objs::tree::{EntryKind, EntryMode};

use crate::tree_id::TreeId;

/// ```
/// use git_reading::ObjectId;
///
/// let ledger = "5626abf0f72e58d7a153368ba57db4c673c0e171";
///
/// assert_eq!(ObjectId::try_from(ledger).expect("a full object id").to_string(), ledger);
/// assert!(ObjectId::try_from("5626abf0f7").is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct ObjectId(pub(crate) gix::ObjectId);

impl fmt::Display for ObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl TryFrom<&str> for ObjectId {
    type Error = NotAnObjectId;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        object_named(spelled)
            .map(Self)
            .ok_or_else(|| NotAnObjectId(spelled.to_owned()))
    }
}

impl std::str::FromStr for ObjectId {
    type Err = NotAnObjectId;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotAnObjectId(String);

impl NotAnObjectId {
    pub fn spelled(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NotAnObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?} is not an object id", self.0)
    }
}

impl std::error::Error for NotAnObjectId {}

pub(crate) fn object_named(spelled: &str) -> Option<gix::ObjectId> {
    match gix::ObjectId::from_hex(spelled.as_bytes()) {
        Ok(id) if id == spelled => Some(id),
        _ => None,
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
