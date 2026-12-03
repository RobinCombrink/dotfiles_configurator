use std::fmt;

use crate::RemoteName;

const URL_SCHEME_SEPARATOR: &str = "://";
const SCP_HOST_SEPARATOR: char = ':';
const PATH_SEPARATOR: char = '/';

/// The repository a push names, git's `<repository>` argument: a remote, or a location — a URL
/// or a path — git pushes to without one.
///
/// ```
/// use git_names::{Location, PushedTo, RemoteName};
///
/// assert_eq!(PushedTo::written("origin"), PushedTo::Remote(RemoteName::origin()));
/// assert_eq!(
///     PushedTo::written("https://github.com/RobinCombrink/dotfiles.git"),
///     PushedTo::Location(Location::Url(
///         "https://github.com/RobinCombrink/dotfiles.git".to_owned()
///     ))
/// );
/// assert_eq!(
///     PushedTo::written("../dotfiles.git"),
///     PushedTo::Location(Location::Path("../dotfiles.git".to_owned()))
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushedTo {
    Remote(RemoteName),
    Location(Location),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Url(String),
    Path(String),
}

impl PushedTo {
    pub fn written(spelled: &str) -> Self {
        if Location::spells_a_url(spelled) {
            return PushedTo::Location(Location::Url(spelled.to_owned()));
        }
        match RemoteName::try_from(spelled) {
            Ok(remote) => PushedTo::Remote(remote),
            Err(_) => PushedTo::Location(Location::Path(spelled.to_owned())),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            PushedTo::Remote(remote) => remote.as_str(),
            PushedTo::Location(location) => location.as_str(),
        }
    }

    pub fn remote(&self) -> Option<&RemoteName> {
        match self {
            PushedTo::Remote(remote) => Some(remote),
            PushedTo::Location(_) => None,
        }
    }
}

impl Location {
    fn spells_a_url(spelled: &str) -> bool {
        if spelled.contains(URL_SCHEME_SEPARATOR) {
            return true;
        }
        let Some((before_the_colon, _)) = spelled.split_once(SCP_HOST_SEPARATOR) else {
            return false;
        };
        let names_a_drive = before_the_colon.len() == 1
            && before_the_colon
                .chars()
                .all(|character| character.is_ascii_alphabetic());
        !before_the_colon.contains(PATH_SEPARATOR) && !names_a_drive
    }

    pub fn as_str(&self) -> &str {
        match self {
            Location::Url(url) => url,
            Location::Path(path) => path,
        }
    }
}

impl fmt::Display for PushedTo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Display for Location {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests;
