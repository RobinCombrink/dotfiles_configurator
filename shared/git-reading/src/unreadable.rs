use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use std::string::FromUtf8Error;
use std::sync::Arc;

use git_names::{Commit, RefName, RemoteName, Revision};
use gix::config::file::SectionRef;
use gix::error::Class;

use crate::tree_id::TreeId;

const PARTIAL_CLONE: &str = "extensions.partialClone";
const REMOTE: &str = "remote";
const PROMISOR: &str = "promisor";
const PARTIAL_CLONE_FILTER: &str = "partialCloneFilter";

#[derive(Debug, Clone)]
pub struct Unreadable {
    pub reading: Reading,
    pub fault: Fault,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} could not be read: {}",
            self.reading, self.fault
        )
    }
}

impl Error for Unreadable {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.fault)
    }
}

#[derive(Debug, Clone)]
pub enum Reading {
    Repository { holding: PathBuf },
    Revision(Revision),
    Reference(RefName),
    RemoteUrl(RemoteName),
    MergeBase { of: Commit, and: Commit },
    Tree { of: Commit },
    Entry { at: String, beneath: TreeId },
    Entries { of: TreeId },
    Difference { from: TreeId, to: TreeId },
}

impl Reading {
    pub(crate) fn failed(self) -> impl FnOnce(Fault) -> Unreadable {
        move |fault| Unreadable {
            reading: self,
            fault,
        }
    }

    pub(crate) fn failed_in(
        self,
        repository: &gix::Repository,
    ) -> impl FnOnce(Fault) -> Unreadable {
        |fault| self.failed()(fault.met_in(repository))
    }
}

impl fmt::Display for Reading {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reading::Repository { holding } => {
                write!(formatter, "the repository holding {}", holding.display())
            }
            Reading::Revision(revision) => write!(formatter, "the revision {revision}"),
            Reading::Reference(reference) => write!(formatter, "the ref {reference}"),
            Reading::MergeBase { of, and } => {
                write!(formatter, "the merge base of {of} and {and}")
            }
            Reading::RemoteUrl(remote) => write!(formatter, "the URL of the remote {remote}"),
            Reading::Tree { of } => write!(formatter, "the tree of {of}"),
            Reading::Entry { at, beneath } => {
                write!(formatter, "the entry at {at} in the tree {beneath}")
            }
            Reading::Entries { of } => write!(formatter, "the entries of the tree {of}"),
            Reading::Difference { from, to } => {
                write!(formatter, "the difference from the tree {from} to {to}")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Fault {
    Store(Arc<gix::Error>),
    Comparison(Arc<gix::diff::tree::Error>),
    NotFetched(Arc<gix::Error>),
    OwnedByAnotherUser,
    ReferenceStorage { named: String },
    NotUtf8(FromUtf8Error),
}

impl Fault {
    fn met_in(self, repository: &gix::Repository) -> Fault {
        match self {
            Fault::Store(error) if names_a_missing_object(&error) && is_partial(repository) => {
                Fault::NotFetched(error)
            }
            met => met,
        }
    }
}

fn names_a_missing_object(error: &gix::Error) -> bool {
    error
        .classify()
        .any(|cause| cause.class() == Class::NotFound && cause.io_kind().is_none())
}

fn is_partial(repository: &gix::Repository) -> bool {
    let configured = repository.config_snapshot();
    let configured = configured.plumbing();
    let promises = |remote: SectionRef<'_>| {
        let named = remote.header().subsection_name();
        remote.value(PARTIAL_CLONE_FILTER).is_some()
            || configured
                .boolean_by(REMOTE, named, PROMISOR)
                .is_ok_and(|promisor| promisor == Some(true))
    };
    configured.string(PARTIAL_CLONE).is_some()
        || configured
            .sections_by_name(REMOTE)
            .is_some_and(|mut remotes| remotes.any(promises))
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Store(error) => write!(formatter, "{error:#}"),
            Fault::Comparison(error) => write!(formatter, "{error:#}"),
            Fault::NotFetched(error) => {
                write!(
                    formatter,
                    "this partial clone has not fetched it: {error:#}"
                )
            }
            Fault::OwnedByAnotherUser => formatter.write_str("it is owned by another user"),
            Fault::ReferenceStorage { named } => write!(
                formatter,
                "its references are kept as {named}, and only files can be read"
            ),
            Fault::NotUtf8(error) => write!(
                formatter,
                "{:?} is not written in UTF-8: {error}",
                String::from_utf8_lossy(error.as_bytes())
            ),
        }
    }
}

impl Error for Fault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Fault::Store(error) | Fault::NotFetched(error) => Some(error.as_ref()),
            Fault::Comparison(error) => Some(error.as_ref()),
            Fault::NotUtf8(error) => Some(error),
            Fault::OwnedByAnotherUser | Fault::ReferenceStorage { .. } => None,
        }
    }
}

impl From<gix::Error> for Fault {
    fn from(error: gix::Error) -> Self {
        Fault::Store(Arc::new(error))
    }
}

impl From<gix::diff::tree::Error> for Fault {
    fn from(error: gix::diff::tree::Error) -> Self {
        match error {
            gix::diff::tree::Error::Failure(error) => error.into(),
            cancelled @ gix::diff::tree::Error::Cancelled => Fault::Comparison(Arc::new(cancelled)),
        }
    }
}

impl From<FromUtf8Error> for Fault {
    fn from(error: FromUtf8Error) -> Self {
        Fault::NotUtf8(error)
    }
}
