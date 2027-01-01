#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod entry;
mod merge_base;
mod object_kind;
mod presence;
mod repository;
#[cfg(feature = "same-answers")]
pub mod same_answers;
mod tracking;
mod tree;
mod tree_id;
mod unreadable;

pub use entry::{Change, Entry, NotAnObjectId, ObjectId};
pub use object_kind::ObjectKind;
pub use presence::Presence;
pub use repository::Repository;
pub use tracking::{OffBranch, Tracking, Why};
pub use tree::Tree;
pub use tree_id::{NotATreeId, TreeId};
pub use unreadable::{
    ComparisonError, DifferenceFault, EntriesFault, EntryFault, HeadFault, MergeBaseFault,
    PresenceFault, RawEntriesFault, ReferenceFault, RemoteUrlFault, RepositoryFault, RevisionFault,
    ShallownessFault, StoreError, TreeFault, Unreadable, UpstreamFault,
};
