#![cfg_attr(test, allow(clippy::disallowed_macros))]

use std::fmt;

use serde::{Deserialize, Serialize};

const PATH_SEPARATORS: [char; 2] = ['/', '\\'];

/// A package's name as cargo admits one: a Unicode identifier start or `_`, followed by identifier
/// characters or `-`.
///
/// ```
/// use cargo_names::PackageName;
///
/// let name = PackageName::try_from("stop-gate").expect("a package name");
///
/// assert_eq!(name.to_string(), "stop-gate");
/// assert_eq!(serde_json::to_string(&name).expect("it serialises"), "\"stop-gate\"");
/// assert!(PackageName::try_from("2fast").is_err());
/// assert!(PackageName::try_from("tools/gate").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[repr(transparent)]
pub struct PackageName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{0:?} is not a package name, which starts with a letter or `_` and holds only letters, \
     digits, `-` and `_`"
)]
pub struct NotAPackageName(pub String);

impl PackageName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PackageName {
    type Error = NotAPackageName;

    fn try_from(candidate: String) -> Result<Self, Self::Error> {
        let mut characters = candidate.chars();
        let starts_as_cargo_requires = characters
            .next()
            .is_some_and(|first| unicode_ident::is_xid_start(first) || first == '_');
        let continues_as_cargo_requires = characters
            .all(|character| unicode_ident::is_xid_continue(character) || character == '-');
        if !(starts_as_cargo_requires && continues_as_cargo_requires) {
            return Err(NotAPackageName(candidate));
        }
        Ok(Self(candidate))
    }
}

impl TryFrom<&str> for PackageName {
    type Error = NotAPackageName;

    fn try_from(candidate: &str) -> Result<Self, Self::Error> {
        Self::try_from(candidate.to_owned())
    }
}

impl std::str::FromStr for PackageName {
    type Err = NotAPackageName;

    fn from_str(candidate: &str) -> Result<Self, Self::Err> {
        Self::try_from(candidate)
    }
}

impl From<PackageName> for String {
    fn from(name: PackageName) -> Self {
        name.0
    }
}

impl fmt::Display for PackageName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for PackageName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for PackageName {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "PackageName".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::PackageName").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "description": "The name Cargo knows a crate by.",
        })
    }
}

/// The bare name of a binary, without the suffix its platform gives the file: never empty, and
/// never holding a path separator, so one binary compares equal to itself wherever it is read.
///
/// ```
/// use cargo_names::{BinaryName, PackageName};
///
/// let package = PackageName::try_from("stop-gate").expect("a package name");
///
/// assert_eq!(
///     BinaryName::from(&package).file_name(),
///     format!("stop-gate{}", std::env::consts::EXE_SUFFIX)
/// );
/// assert!(BinaryName::try_from("bin/rg").is_err());
/// assert!(BinaryName::try_from("").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[repr(transparent)]
pub struct BinaryName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a binary name, which is a name that is not empty and holds no / or \\")]
pub struct NotABinaryName(pub String);

impl BinaryName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn file_name(&self) -> String {
        format!("{self}{}", std::env::consts::EXE_SUFFIX)
    }
}

impl TryFrom<String> for BinaryName {
    type Error = NotABinaryName;

    fn try_from(candidate: String) -> Result<Self, Self::Error> {
        if candidate.is_empty() || candidate.contains(PATH_SEPARATORS) {
            return Err(NotABinaryName(candidate));
        }
        Ok(Self(candidate))
    }
}

impl TryFrom<&str> for BinaryName {
    type Error = NotABinaryName;

    fn try_from(candidate: &str) -> Result<Self, Self::Error> {
        Self::try_from(candidate.to_owned())
    }
}

impl std::str::FromStr for BinaryName {
    type Err = NotABinaryName;

    fn from_str(candidate: &str) -> Result<Self, Self::Err> {
        Self::try_from(candidate)
    }
}

impl From<BinaryName> for String {
    fn from(name: BinaryName) -> Self {
        name.0
    }
}

impl From<&PackageName> for BinaryName {
    fn from(package: &PackageName) -> Self {
        Self(package.0.clone())
    }
}

impl fmt::Display for BinaryName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for BinaryName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests;
