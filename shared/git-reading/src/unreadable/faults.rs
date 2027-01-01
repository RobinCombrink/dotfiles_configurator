use std::error::Error;
use std::fmt;
use std::string::FromUtf8Error;
use std::sync::Arc;

use git_names::NotARefName;

#[derive(Debug, Clone)]
pub struct StoreError(Arc<gix::Error>);

impl StoreError {
    pub(crate) fn of(error: gix::Error) -> Self {
        StoreError(Arc::new(error))
    }

    fn raised(&self) -> &(dyn Error + 'static) {
        self.0.as_ref()
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:#}", self.0)
    }
}

#[derive(Debug, Clone)]
pub struct ComparisonError(Arc<gix::diff::tree::Error>);

impl ComparisonError {
    pub(crate) fn of(error: gix::diff::tree::Error) -> Self {
        ComparisonError(Arc::new(error))
    }

    fn raised(&self) -> &(dyn Error + 'static) {
        self.0.as_ref()
    }
}

impl fmt::Display for ComparisonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:#}", self.0)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum ObjectFault {
    Store(StoreError),
    NotFetched(StoreError),
}

fn not_fetched(error: &StoreError, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(formatter, "this partial clone has not fetched it: {error}")
}

fn not_utf8(error: &FromUtf8Error, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
        formatter,
        "{:?} is not written in UTF-8: {error}",
        String::from_utf8_lossy(error.as_bytes())
    )
}

macro_rules! faults_of_reading_an_object {
    ($($fault:ident),+ $(,)?) => {
        $(
            #[derive(Debug, Clone)]
            pub enum $fault {
                Store(StoreError),
                NotFetched(StoreError),
            }

            impl From<ObjectFault> for $fault {
                fn from(fault: ObjectFault) -> Self {
                    match fault {
                        ObjectFault::Store(error) => $fault::Store(error),
                        ObjectFault::NotFetched(error) => $fault::NotFetched(error),
                    }
                }
            }

            impl fmt::Display for $fault {
                fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    match self {
                        $fault::Store(error) => error.fmt(formatter),
                        $fault::NotFetched(error) => not_fetched(error, formatter),
                    }
                }
            }

            impl Error for $fault {
                fn source(&self) -> Option<&(dyn Error + 'static)> {
                    match self {
                        $fault::Store(error) | $fault::NotFetched(error) => Some(error.raised()),
                    }
                }
            }
        )+
    };
}

faults_of_reading_an_object!(
    RevisionFault,
    ReferenceFault,
    MergeBaseFault,
    TreeFault,
    EntryFault,
    RawEntriesFault,
);

macro_rules! faults_of_the_store_alone {
    ($($fault:ident),+ $(,)?) => {
        $(
            #[derive(Debug, Clone)]
            pub enum $fault {
                Store(StoreError),
            }

            impl fmt::Display for $fault {
                fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    match self {
                        $fault::Store(error) => error.fmt(formatter),
                    }
                }
            }

            impl Error for $fault {
                fn source(&self) -> Option<&(dyn Error + 'static)> {
                    match self {
                        $fault::Store(error) => Some(error.raised()),
                    }
                }
            }
        )+
    };
}

faults_of_the_store_alone!(PresenceFault, ShallownessFault);

#[derive(Debug, Clone)]
pub enum RepositoryFault {
    Store(StoreError),
    Absent(StoreError),
    OwnedByAnotherUser,
    ReferenceStorage { named: String },
}

impl fmt::Display for RepositoryFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RepositoryFault::Store(error) => error.fmt(formatter),
            RepositoryFault::Absent(_) => formatter.write_str("no repository is there"),
            RepositoryFault::OwnedByAnotherUser => {
                formatter.write_str("it is owned by another user")
            }
            RepositoryFault::ReferenceStorage { named } => write!(
                formatter,
                "its references are kept as {named}, and only files can be read"
            ),
        }
    }
}

impl Error for RepositoryFault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            RepositoryFault::Store(error) | RepositoryFault::Absent(error) => Some(error.raised()),
            RepositoryFault::OwnedByAnotherUser | RepositoryFault::ReferenceStorage { .. } => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum HeadFault {
    Store(StoreError),
    Absent,
    NotUtf8(FromUtf8Error),
    NotARef(NotARefName),
}

impl fmt::Display for HeadFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeadFault::Store(error) => error.fmt(formatter),
            HeadFault::Absent => formatter.write_str("the repository holds none"),
            HeadFault::NotUtf8(error) => not_utf8(error, formatter),
            HeadFault::NotARef(error) => error.fmt(formatter),
        }
    }
}

impl Error for HeadFault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            HeadFault::Store(error) => Some(error.raised()),
            HeadFault::Absent => None,
            HeadFault::NotUtf8(error) => Some(error),
            HeadFault::NotARef(error) => Some(error),
        }
    }
}

#[derive(Debug, Clone)]
pub enum UpstreamFault {
    Configuration(StoreError),
    NotUtf8(FromUtf8Error),
    NotARef(NotARefName),
}

impl fmt::Display for UpstreamFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpstreamFault::Configuration(error) => error.fmt(formatter),
            UpstreamFault::NotUtf8(error) => not_utf8(error, formatter),
            UpstreamFault::NotARef(error) => error.fmt(formatter),
        }
    }
}

impl Error for UpstreamFault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            UpstreamFault::Configuration(error) => Some(error.raised()),
            UpstreamFault::NotUtf8(error) => Some(error),
            UpstreamFault::NotARef(error) => Some(error),
        }
    }
}

#[derive(Debug, Clone)]
pub enum RemoteUrlFault {
    NotUtf8(FromUtf8Error),
}

impl fmt::Display for RemoteUrlFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RemoteUrlFault::NotUtf8(error) => not_utf8(error, formatter),
        }
    }
}

impl Error for RemoteUrlFault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            RemoteUrlFault::NotUtf8(error) => Some(error),
        }
    }
}

#[derive(Debug, Clone)]
pub enum EntriesFault {
    Store(StoreError),
    NotFetched(StoreError),
    NotUtf8(FromUtf8Error),
}

impl From<ObjectFault> for EntriesFault {
    fn from(fault: ObjectFault) -> Self {
        match fault {
            ObjectFault::Store(error) => EntriesFault::Store(error),
            ObjectFault::NotFetched(error) => EntriesFault::NotFetched(error),
        }
    }
}

impl fmt::Display for EntriesFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EntriesFault::Store(error) => error.fmt(formatter),
            EntriesFault::NotFetched(error) => not_fetched(error, formatter),
            EntriesFault::NotUtf8(error) => not_utf8(error, formatter),
        }
    }
}

impl Error for EntriesFault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            EntriesFault::Store(error) | EntriesFault::NotFetched(error) => Some(error.raised()),
            EntriesFault::NotUtf8(error) => Some(error),
        }
    }
}

#[derive(Debug, Clone)]
pub enum DifferenceFault {
    Store(StoreError),
    NotFetched(StoreError),
    Comparison(ComparisonError),
    NotUtf8(FromUtf8Error),
}

impl From<ObjectFault> for DifferenceFault {
    fn from(fault: ObjectFault) -> Self {
        match fault {
            ObjectFault::Store(error) => DifferenceFault::Store(error),
            ObjectFault::NotFetched(error) => DifferenceFault::NotFetched(error),
        }
    }
}

impl fmt::Display for DifferenceFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DifferenceFault::Store(error) => error.fmt(formatter),
            DifferenceFault::NotFetched(error) => not_fetched(error, formatter),
            DifferenceFault::Comparison(error) => error.fmt(formatter),
            DifferenceFault::NotUtf8(error) => not_utf8(error, formatter),
        }
    }
}

impl Error for DifferenceFault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            DifferenceFault::Store(error) | DifferenceFault::NotFetched(error) => {
                Some(error.raised())
            }
            DifferenceFault::Comparison(error) => Some(error.raised()),
            DifferenceFault::NotUtf8(error) => Some(error),
        }
    }
}
