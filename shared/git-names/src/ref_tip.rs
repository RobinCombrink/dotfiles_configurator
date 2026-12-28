use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Commit, NotACommit};

const ABSENT: &str = "0000000000000000000000000000000000000000";

/// A ref's tip where the ref may not exist, spelled as git spells it: a commit, or git's all-zero
/// name for no ref at all.
///
/// ```
/// use git_names::{Commit, RefTip};
///
/// let named = "2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2";
/// let absent = "0000000000000000000000000000000000000000";
///
/// assert_eq!(RefTip::try_from(absent), Ok(RefTip::Absent));
/// assert_eq!(RefTip::try_from(named), Ok(RefTip::At(Commit::try_from(named).expect("a commit"))));
/// assert_eq!(RefTip::Absent.to_string(), absent);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum RefTip {
    At(Commit),
    Absent,
}

impl fmt::Display for RefTip {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefTip::At(commit) => commit.fmt(formatter),
            RefTip::Absent => formatter.write_str(ABSENT),
        }
    }
}

impl TryFrom<&str> for RefTip {
    type Error = NotACommit;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        if spelled == ABSENT {
            return Ok(RefTip::Absent);
        }
        Commit::try_from(spelled).map(RefTip::At)
    }
}

impl std::str::FromStr for RefTip {
    type Err = NotACommit;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

impl TryFrom<String> for RefTip {
    type Error = NotACommit;

    fn try_from(spelled: String) -> Result<Self, Self::Error> {
        RefTip::try_from(spelled.as_str())
    }
}

impl From<RefTip> for String {
    fn from(tip: RefTip) -> Self {
        tip.to_string()
    }
}

#[cfg(test)]
mod tests;
