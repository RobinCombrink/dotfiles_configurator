use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use std::string::FromUtf8Error;
use std::sync::Arc;

use git_names::{Commit, RefName, Revision};

use crate::tree_id::TreeId;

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
    MergeBase { of: Commit, and: Commit },
    Tree { of: Commit },
    Blob { at: String, beneath: TreeId },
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
            Reading::Tree { of } => write!(formatter, "the tree of {of}"),
            Reading::Blob { at, beneath } => {
                write!(formatter, "the blob at {at} in the tree {beneath}")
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
    ReferenceStorage { named: String },
    PathNotUtf8(FromUtf8Error),
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Store(error) => write!(formatter, "{error:#}"),
            Fault::Comparison(error) => write!(formatter, "{error:#}"),
            Fault::ReferenceStorage { named } => write!(
                formatter,
                "its references are kept as {named}, and only files can be read"
            ),
            Fault::PathNotUtf8(error) => write!(
                formatter,
                "{:?} is not named in UTF-8: {error}",
                String::from_utf8_lossy(error.as_bytes())
            ),
        }
    }
}

impl Error for Fault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Fault::Store(error) => Some(error.as_ref()),
            Fault::Comparison(error) => Some(error.as_ref()),
            Fault::PathNotUtf8(error) => Some(error),
            Fault::ReferenceStorage { .. } => None,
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
        Fault::Comparison(Arc::new(error))
    }
}

impl From<FromUtf8Error> for Fault {
    fn from(error: FromUtf8Error) -> Self {
        Fault::PathNotUtf8(error)
    }
}
