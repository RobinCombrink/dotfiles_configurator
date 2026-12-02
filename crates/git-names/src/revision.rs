use std::fmt;
use std::num::NonZeroU32;

use crate::commit::Commit;
use crate::reference::{BranchName, RefName};

const HEAD: &str = "HEAD";

/// Something git resolves to a commit, spelled the way git reads it. A branch is spelled by its
/// full ref, so a tag of the same name never answers for it.
///
/// ```
/// use std::num::NonZeroU32;
///
/// use git_names::{BranchName, Revision};
///
/// let parent = Revision::Ancestor {
///     of: Box::new(Revision::Head),
///     generations: NonZeroU32::MIN,
/// };
/// let ledger = Revision::from(BranchName::try_from("ledger").expect("a branch name"));
///
/// assert_eq!(parent.to_string(), "HEAD~1");
/// assert_eq!(ledger.to_string(), "refs/heads/ledger");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Revision {
    Commit(Commit),
    Branch(BranchName),
    Ref(RefName),
    Head,
    Ancestor {
        of: Box<Revision>,
        generations: NonZeroU32,
    },
}

impl fmt::Display for Revision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Revision::Commit(commit) => commit.fmt(formatter),
            Revision::Branch(branch) => branch.local_reference().fmt(formatter),
            Revision::Ref(reference) => reference.fmt(formatter),
            Revision::Head => formatter.write_str(HEAD),
            Revision::Ancestor { of, generations } => write!(formatter, "{of}~{generations}"),
        }
    }
}

impl From<Commit> for Revision {
    fn from(commit: Commit) -> Self {
        Revision::Commit(commit)
    }
}

impl From<BranchName> for Revision {
    fn from(branch: BranchName) -> Self {
        Revision::Branch(branch)
    }
}

impl From<RefName> for Revision {
    fn from(reference: RefName) -> Self {
        Revision::Ref(reference)
    }
}

#[cfg(test)]
mod tests;
