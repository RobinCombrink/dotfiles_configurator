use std::fmt;

use serde::{Deserialize, Serialize};

use crate::entry::object_named;

/// ```
/// use git_reading::TreeId;
///
/// let empty = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
///
/// assert_eq!(TreeId::try_from(empty).expect("a full tree id").to_string(), empty);
/// assert!(TreeId::try_from("4b825dc642").is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[repr(transparent)]
pub struct TreeId(pub(crate) gix::ObjectId);

impl fmt::Display for TreeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl TryFrom<&str> for TreeId {
    type Error = NotATreeId;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        object_named(spelled)
            .map(Self)
            .ok_or_else(|| NotATreeId(spelled.to_owned()))
    }
}

impl std::str::FromStr for TreeId {
    type Err = NotATreeId;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

impl TryFrom<String> for TreeId {
    type Error = NotATreeId;

    fn try_from(spelled: String) -> Result<Self, Self::Error> {
        TreeId::try_from(spelled.as_str())
    }
}

impl From<TreeId> for String {
    fn from(tree: TreeId) -> Self {
        tree.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotATreeId(String);

impl NotATreeId {
    pub fn spelled(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NotATreeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?} is not a tree id", self.0)
    }
}

impl std::error::Error for NotATreeId {}

#[cfg(test)]
mod tests;
