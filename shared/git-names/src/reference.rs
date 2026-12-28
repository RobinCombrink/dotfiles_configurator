use std::fmt;

use serde::{Deserialize, Serialize};

use crate::remote::RemoteName;

const REFS: &str = "refs/";
const LOCAL_BRANCHES: &str = "refs/heads/";
const REMOTE_HEAD: &str = "HEAD";
pub(crate) const FORBIDDEN: [char; 7] = ['~', '^', ':', '?', '*', '[', '\\'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatRule {
    Empty,
    TwoDots,
    ControlOrSpace,
    Forbidden(char),
    LeadingDash,
    TrailingSlash,
    TrailingLock,
    AtBrace,
}

impl fmt::Display for FormatRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatRule::Empty => formatter.write_str("it is empty"),
            FormatRule::TwoDots => formatter.write_str("it holds `..`"),
            FormatRule::ControlOrSpace => {
                formatter.write_str("it holds a control character or a space")
            }
            FormatRule::Forbidden(character) => write!(formatter, "it holds `{character}`"),
            FormatRule::LeadingDash => formatter.write_str("it begins with `-`"),
            FormatRule::TrailingSlash => formatter.write_str("it ends with `/`"),
            FormatRule::TrailingLock => formatter.write_str("it ends with `.lock`"),
            FormatRule::AtBrace => formatter.write_str("it holds `@{`"),
        }
    }
}

fn broken_rule(spelled: &str) -> Option<FormatRule> {
    if spelled.is_empty() {
        return Some(FormatRule::Empty);
    }
    if spelled.contains("..") {
        return Some(FormatRule::TwoDots);
    }
    if spelled
        .chars()
        .any(|character| character.is_ascii_control() || character == ' ')
    {
        return Some(FormatRule::ControlOrSpace);
    }
    if let Some(forbidden) = spelled
        .chars()
        .find(|character| FORBIDDEN.contains(character))
    {
        return Some(FormatRule::Forbidden(forbidden));
    }
    if spelled.starts_with('-') {
        return Some(FormatRule::LeadingDash);
    }
    if spelled.ends_with('/') {
        return Some(FormatRule::TrailingSlash);
    }
    if spelled.ends_with(".lock") {
        return Some(FormatRule::TrailingLock);
    }
    if spelled.contains("@{") {
        return Some(FormatRule::AtBrace);
    }
    None
}

/// A local branch, by the name `git switch` takes.
///
/// ```
/// use git_names::BranchName;
///
/// assert!(BranchName::try_from("lane-1003").is_ok());
/// assert!(BranchName::try_from("lane..1003").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BranchName(String);

impl BranchName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn local_reference(&self) -> RefName {
        RefName(format!("{LOCAL_BRANCHES}{}", self.0))
    }

    pub fn remote_reference(&self, remote: &RemoteName) -> RefName {
        RefName(format!("{}{}", remote.branches_prefix(), self.0))
    }
}

impl fmt::Display for BranchName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<&str> for BranchName {
    type Error = NotABranchName;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        match broken_rule(spelled) {
            Some(because) => Err(NotABranchName {
                spelled: spelled.to_owned(),
                because,
            }),
            None => Ok(Self(spelled.to_owned())),
        }
    }
}

impl std::str::FromStr for BranchName {
    type Err = NotABranchName;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

impl TryFrom<String> for BranchName {
    type Error = NotABranchName;

    fn try_from(spelled: String) -> Result<Self, Self::Error> {
        BranchName::try_from(spelled.as_str())
    }
}

impl From<BranchName> for String {
    fn from(branch: BranchName) -> Self {
        branch.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotABranchName {
    pub spelled: String,
    pub because: FormatRule,
}

impl fmt::Display for NotABranchName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} is not a branch name: {}",
            self.spelled, self.because
        )
    }
}

impl std::error::Error for NotABranchName {}

/// A full ref, beneath `refs/`.
///
/// ```
/// use git_names::{BranchName, RefName};
///
/// let reference = RefName::try_from("refs/heads/lane-1003").expect("a ref");
///
/// assert_eq!(reference.local_branch(), BranchName::try_from("lane-1003").ok());
/// assert!(RefName::try_from("lane-1003").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RefName(String);

impl RefName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn local_branch(&self) -> Option<BranchName> {
        self.branch_beneath(LOCAL_BRANCHES)
    }

    pub fn remote_branch(&self, remote: &RemoteName) -> Option<BranchName> {
        self.branch_beneath(&remote.branches_prefix())
    }

    pub fn remote_head(remote: &RemoteName) -> RefName {
        RefName(format!("{}{REMOTE_HEAD}", remote.branches_prefix()))
    }

    fn branch_beneath(&self, prefix: &str) -> Option<BranchName> {
        let named = self.0.strip_prefix(prefix)?;
        match broken_rule(named) {
            Some(_) => None,
            None => Some(BranchName(named.to_owned())),
        }
    }
}

impl fmt::Display for RefName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<&str> for RefName {
    type Error = NotARefName;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        let refused = |because: RefNameRule| NotARefName {
            spelled: spelled.to_owned(),
            because,
        };
        if let Some(broken) = broken_rule(spelled) {
            return Err(refused(RefNameRule::Format(broken)));
        }
        if !spelled.starts_with(REFS) {
            return Err(refused(RefNameRule::OutsideRefs));
        }
        Ok(Self(spelled.to_owned()))
    }
}

impl std::str::FromStr for RefName {
    type Err = NotARefName;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

impl TryFrom<String> for RefName {
    type Error = NotARefName;

    fn try_from(spelled: String) -> Result<Self, Self::Error> {
        RefName::try_from(spelled.as_str())
    }
}

impl From<RefName> for String {
    fn from(reference: RefName) -> Self {
        reference.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefNameRule {
    Format(FormatRule),
    OutsideRefs,
}

impl fmt::Display for RefNameRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefNameRule::Format(rule) => rule.fmt(formatter),
            RefNameRule::OutsideRefs => write!(formatter, "it does not begin with `{REFS}`"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotARefName {
    pub spelled: String,
    pub because: RefNameRule,
}

impl fmt::Display for NotARefName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} is not a ref: {}",
            self.spelled, self.because
        )
    }
}

impl std::error::Error for NotARefName {}

#[cfg(test)]
mod tests;
