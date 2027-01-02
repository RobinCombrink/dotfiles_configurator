use std::fmt::Display;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Version(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a version; a version starts with a digit")]
pub struct NotAVersion(pub String);

// ADR 0016
impl TryFrom<&str> for Version {
    type Error = NotAVersion;

    /// ```
    /// use configuration::Version;
    ///
    /// assert_eq!(Version::try_from("v3.2.0"), Version::try_from("3.2.0"));
    /// assert!(Version::try_from("version").is_err());
    /// ```
    fn try_from(spelled: &str) -> Result<Self, Self::Error> {
        let without_prefix = spelled.strip_prefix('v').unwrap_or(spelled);

        match without_prefix.starts_with(|character: char| character.is_ascii_digit()) {
            true => Ok(Self(without_prefix.to_owned())),
            false => Err(NotAVersion(spelled.to_owned())),
        }
    }
}

impl std::str::FromStr for Version {
    type Err = NotAVersion;

    fn from_str(spelled: &str) -> Result<Self, Self::Err> {
        Self::try_from(spelled)
    }
}

impl Display for Version {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
#[path = "version/tests.rs"]
mod tests;
