#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod closure;
mod directory;
mod exclusion;
mod files;
#[cfg(feature = "at-commit")]
mod fingerprint;
mod loading;
mod lock;
mod member;
#[cfg(feature = "oracle")]
pub mod oracle;
mod refusal;
#[cfg(test)]
mod seeders;
mod source;
mod targets;
mod workspace;

pub use closure::{Build, Kind, Reached, Test};
pub use directory::MemberDirectory;
#[cfg(feature = "at-commit")]
pub use fingerprint::{
    Fingerprint, FingerprintDifference, PinnedFault, PinnedPackage, PinnedRepositories,
    PinnedSource,
};
pub use lock::{LockClosure, Locked, LockedDependency, LockedPackage};
pub use member::{
    Binding, Dependency, DependencyKind, EDITION, Member, Resolver, Target, TargetKind,
    TargetSource,
};
pub use refusal::{Fault, LoadRefusal, LockRefusal, MetadataUnreadable, UnsupportedLayout};
#[cfg(feature = "at-commit")]
pub use source::AtCommit;
pub use source::{Readable, Source, WorkingTree};
pub use workspace::Workspace;
