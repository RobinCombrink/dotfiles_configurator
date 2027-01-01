mod faults;

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use git_names::{BranchName, Commit, RefName, RemoteName, Revision};

use crate::tree_id::TreeId;

pub(crate) use faults::ObjectFault;
pub use faults::{
    ComparisonError, DifferenceFault, EntriesFault, EntryFault, HeadFault, MergeBaseFault,
    PresenceFault, RawEntriesFault, ReferenceFault, RemoteUrlFault, RepositoryFault, RevisionFault,
    ShallownessFault, StoreError, TreeFault, UpstreamFault,
};

/// Why one reading of a repository failed, holding only the faults that reading can have.
///
/// ```
/// use git_reading::{RepositoryFault, Unreadable};
///
/// let refused = Unreadable::Repository {
///     holding: "/srv/ledger".into(),
///     fault: RepositoryFault::OwnedByAnotherUser,
/// };
///
/// assert_eq!(
///     refused.to_string(),
///     "the repository holding /srv/ledger could not be read: it is owned by another user"
/// );
/// ```
///
/// ```compile_fail,E0308
/// use git_reading::{TreeFault, Unreadable};
///
/// fn of_another_reading(fault: TreeFault) -> Unreadable {
///     Unreadable::Repository {
///         holding: "/srv/ledger".into(),
///         fault,
///     }
/// }
/// ```
#[derive(Debug, Clone)]
pub enum Unreadable {
    Repository {
        holding: PathBuf,
        fault: RepositoryFault,
    },
    Revision {
        revision: Revision,
        fault: RevisionFault,
    },
    Reference {
        reference: RefName,
        fault: ReferenceFault,
    },
    Head {
        fault: HeadFault,
    },
    Upstream {
        of: BranchName,
        fault: UpstreamFault,
    },
    Presence {
        of: Commit,
        fault: PresenceFault,
    },
    Shallowness {
        fault: ShallownessFault,
    },
    RemoteUrl {
        remote: RemoteName,
        fault: RemoteUrlFault,
    },
    MergeBase {
        of: Commit,
        and: Commit,
        fault: MergeBaseFault,
    },
    Tree {
        of: Commit,
        fault: TreeFault,
    },
    Entry {
        at: String,
        beneath: TreeId,
        fault: EntryFault,
    },
    Entries {
        of: TreeId,
        fault: EntriesFault,
    },
    RawEntries {
        of: TreeId,
        fault: RawEntriesFault,
    },
    Difference {
        from: TreeId,
        to: TreeId,
        fault: DifferenceFault,
    },
}

impl Unreadable {
    fn fault(&self) -> &(dyn Error + 'static) {
        match self {
            Unreadable::Repository { fault, .. } => fault,
            Unreadable::Revision { fault, .. } => fault,
            Unreadable::Reference { fault, .. } => fault,
            Unreadable::Head { fault } => fault,
            Unreadable::Upstream { fault, .. } => fault,
            Unreadable::Presence { fault, .. } => fault,
            Unreadable::Shallowness { fault } => fault,
            Unreadable::RemoteUrl { fault, .. } => fault,
            Unreadable::MergeBase { fault, .. } => fault,
            Unreadable::Tree { fault, .. } => fault,
            Unreadable::Entry { fault, .. } => fault,
            Unreadable::Entries { fault, .. } => fault,
            Unreadable::RawEntries { fault, .. } => fault,
            Unreadable::Difference { fault, .. } => fault,
        }
    }
}

impl fmt::Display for Unreadable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unreadable::Repository { holding, .. } => {
                write!(formatter, "the repository holding {}", holding.display())
            }
            Unreadable::Revision { revision, .. } => write!(formatter, "the revision {revision}"),
            Unreadable::Reference { reference, .. } => write!(formatter, "the ref {reference}"),
            Unreadable::Head { .. } => formatter.write_str("HEAD"),
            Unreadable::Upstream { of, .. } => write!(formatter, "the upstream of {of}"),
            Unreadable::Presence { of, .. } => write!(formatter, "the presence of {of}"),
            Unreadable::Shallowness { .. } => {
                formatter.write_str("whether the repository is shallow")
            }
            Unreadable::RemoteUrl { remote, .. } => {
                write!(formatter, "the URL of the remote {remote}")
            }
            Unreadable::MergeBase { of, and, .. } => {
                write!(formatter, "the merge base of {of} and {and}")
            }
            Unreadable::Tree { of, .. } => write!(formatter, "the tree of {of}"),
            Unreadable::Entry { at, beneath, .. } => {
                write!(formatter, "the entry at {at} in the tree {beneath}")
            }
            Unreadable::Entries { of, .. } | Unreadable::RawEntries { of, .. } => {
                write!(formatter, "the entries of the tree {of}")
            }
            Unreadable::Difference { from, to, .. } => {
                write!(formatter, "the difference from the tree {from} to {to}")
            }
        }?;
        write!(formatter, " could not be read: {}", self.fault())
    }
}

impl Error for Unreadable {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.fault())
    }
}
