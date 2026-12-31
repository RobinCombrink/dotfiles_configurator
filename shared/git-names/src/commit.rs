use std::fmt;

use serde::{Deserialize, Serialize};

pub const UNRECORDED: &str = "unrecorded";

const COMMIT_LENGTH: usize = 40;
const ABBREVIATED_LENGTH: usize = 10;

/// A commit by its full object name: forty lower-case hexadecimal characters, so one commit has
/// one spelling and two are never compared at different widths.
///
/// ```
/// use git_names::Commit;
///
/// let head = Commit::try_from("2ac2ed19bd0c4f1b5d2e6b5a1c3f8d0091ab77e2").expect("a full commit");
///
/// assert_eq!(head.abbreviated(), "2ac2ed19bd");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Commit(String);

impl Commit {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn abbreviated(&self) -> &str {
        &self.0[..ABBREVIATED_LENGTH]
    }
}

impl fmt::Display for Commit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<&str> for Commit {
    type Error = NotACommit;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        let spelled_as_a_commit = spelled.len() == COMMIT_LENGTH
            && spelled
                .chars()
                .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character));
        if !spelled_as_a_commit {
            return Err(NotACommit(spelled.to_owned()));
        }
        Ok(Self(spelled.to_owned()))
    }
}

impl std::str::FromStr for Commit {
    type Err = NotACommit;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

impl TryFrom<String> for Commit {
    type Error = NotACommit;

    fn try_from(spelled: String) -> Result<Self, Self::Error> {
        Commit::try_from(spelled.as_str())
    }
}

impl From<Commit> for String {
    fn from(commit: Commit) -> Self {
        commit.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotACommit(String);

impl NotACommit {
    pub fn spelled(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NotACommit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?} is not a commit", self.0)
    }
}

impl std::error::Error for NotACommit {}

#[cfg(test)]
mod tests;
