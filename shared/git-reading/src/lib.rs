#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod entry;
mod merge_base;
mod repository;
#[cfg(feature = "same-answers")]
pub mod same_answers;
mod tree;
mod tree_id;
mod unreadable;

pub use entry::{Change, Entry, NotAnObjectId, ObjectId};
pub use repository::Repository;
pub use tree::Tree;
pub use tree_id::{NotATreeId, TreeId};
pub use unreadable::{
    ComparisonError, DifferenceFault, EntriesFault, EntryFault, MergeBaseFault, ReferenceFault,
    RemoteUrlFault, RepositoryFault, RevisionFault, StoreError, TreeFault, Unreadable,
};
