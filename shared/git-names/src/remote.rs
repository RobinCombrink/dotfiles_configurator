use std::fmt;

use crate::reference::FORBIDDEN;

const ORIGIN: &str = "origin";
const REMOTE_BRANCHES: &str = "refs/remotes/";

/// A remote, by the name `git remote` lists it under.
///
/// ```
/// use git_names::RemoteName;
///
/// assert_eq!(RemoteName::origin().as_str(), "origin");
/// assert_eq!(RemoteName::origin().branches_prefix(), "refs/remotes/origin/");
/// assert!(RemoteName::try_from("origin/main").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RemoteName(String);

impl RemoteName {
    pub fn origin() -> Self {
        Self(ORIGIN.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn branches_prefix(&self) -> String {
        format!("{REMOTE_BRANCHES}{}/", self.0)
    }
}

impl fmt::Display for RemoteName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<&str> for RemoteName {
    type Error = NotARemoteName;

    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        match broken_rule(spelled) {
            Some(because) => Err(NotARemoteName {
                spelled: spelled.to_owned(),
                because,
            }),
            None => Ok(Self(spelled.to_owned())),
        }
    }
}

impl std::str::FromStr for RemoteName {
    type Err = NotARemoteName;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

fn broken_rule(spelled: &str) -> Option<RemoteNameRule> {
    if spelled.is_empty() {
        return Some(RemoteNameRule::Empty);
    }
    if spelled.contains('/') {
        return Some(RemoteNameRule::Slash);
    }
    if spelled.chars().any(char::is_whitespace) {
        return Some(RemoteNameRule::Whitespace);
    }
    if spelled.chars().any(char::is_control) {
        return Some(RemoteNameRule::Control);
    }
    if let Some(forbidden) = spelled
        .chars()
        .find(|character| FORBIDDEN.contains(character))
    {
        return Some(RemoteNameRule::Forbidden(forbidden));
    }
    if spelled.contains("..") {
        return Some(RemoteNameRule::TwoDots);
    }
    if spelled.contains("@{") {
        return Some(RemoteNameRule::AtBrace);
    }
    if spelled.starts_with('.') {
        return Some(RemoteNameRule::LeadingDot);
    }
    if spelled.ends_with(".lock") {
        return Some(RemoteNameRule::TrailingLock);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteNameRule {
    Empty,
    Slash,
    Whitespace,
    Control,
    Forbidden(char),
    TwoDots,
    AtBrace,
    LeadingDot,
    TrailingLock,
}

impl fmt::Display for RemoteNameRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RemoteNameRule::Empty => formatter.write_str("it is empty"),
            RemoteNameRule::Slash => formatter.write_str("it holds `/`"),
            RemoteNameRule::Whitespace => formatter.write_str("it holds whitespace"),
            RemoteNameRule::Control => formatter.write_str("it holds a control character"),
            RemoteNameRule::Forbidden(character) => write!(formatter, "it holds `{character}`"),
            RemoteNameRule::TwoDots => formatter.write_str("it holds `..`"),
            RemoteNameRule::AtBrace => formatter.write_str("it holds `@{`"),
            RemoteNameRule::LeadingDot => formatter.write_str("it begins with `.`"),
            RemoteNameRule::TrailingLock => formatter.write_str("it ends with `.lock`"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotARemoteName {
    pub spelled: String,
    pub because: RemoteNameRule,
}

impl fmt::Display for NotARemoteName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} is not a remote name: {}",
            self.spelled, self.because
        )
    }
}

impl std::error::Error for NotARemoteName {}

#[cfg(test)]
mod tests;
