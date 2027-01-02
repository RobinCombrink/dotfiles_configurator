use {
    schemars::JsonSchema,
    serde::{Deserialize, Serialize},
    std::{
        cmp::Ordering,
        fmt::Display,
        hash::{Hash, Hasher},
    },
};

/// The one version of a .NET global tool a configuration pins, or the version dotnet reports one
/// installed or published at, read and ordered as NuGet reads and orders versions. It displays as
/// it was written, though versions written differently can be equal.
///
/// ```
/// # use configuration::DotnetToolVersion;
/// let version = |stated| DotnetToolVersion::try_from(stated).unwrap();
///
/// assert!(version("11.3.0.10298") > version("11.3.0.1"));
/// assert_eq!(version("5.0"), version("5.0.0.0"));
/// assert_eq!(version("5.0").to_string(), "5.0");
/// assert!(DotnetToolVersion::try_from("1.2.3.4.5").is_err());
/// ```
#[derive(Debug, Clone)]
pub struct DotnetToolVersion {
    stated: String,
    precedence: Precedence,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Precedence {
    parts_to_the_last_nonzero: Vec<WholeNumber>,
    stage: Stage,
}

const MOST_PARTS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Stage {
    PreRelease(Vec<Label>),
    Release,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Label {
    Number(WholeNumber),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct WholeNumber {
    length: usize,
    significant_digits: String,
}

impl WholeNumber {
    fn written_as(digits: &str) -> Option<Self> {
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let significant_digits = digits.trim_start_matches('0').to_owned();
        Some(Self {
            length: significant_digits.len(),
            significant_digits,
        })
    }

    fn is_zero(&self) -> bool {
        self.length == 0
    }
}

impl Label {
    fn written_as(identifier: &str) -> Option<Self> {
        match WholeNumber::written_as(identifier) {
            Some(_) if identifier.len() > 1 && identifier.starts_with('0') => None,
            Some(number) => Some(Label::Number(number)),
            None => {
                is_an_identifier(identifier).then(|| Label::Text(identifier.to_ascii_lowercase()))
            }
        }
    }
}

fn is_an_identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{stated:?} is not an exact version ({reason}); a .NET tool is pinned to one version written \
     as NuGet writes it, with one to four numeric parts"
)]
pub struct NotANugetVersion {
    pub stated: String,
    pub reason: NugetVersionFault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NugetVersionFault {
    #[error("one of its parts is not a number")]
    PartNotANumber,
    #[error("it has more than four numeric parts")]
    MoreThanFourParts,
    #[error("NuGet does not read its pre-release label")]
    UnreadablePreRelease,
    #[error("NuGet does not read its build metadata")]
    UnreadableMetadata,
}

impl Precedence {
    fn of(stated: &str) -> Result<Self, NugetVersionFault> {
        let (version, metadata) = match stated.split_once('+') {
            Some((version, metadata)) => (version, Some(metadata)),
            None => (stated, None),
        };
        if metadata.is_some_and(|metadata| !metadata.split('.').all(is_an_identifier)) {
            return Err(NugetVersionFault::UnreadableMetadata);
        }
        let (numbers, labels) = match version.split_once('-') {
            Some((numbers, labels)) => (numbers, Some(labels)),
            None => (version, None),
        };

        let mut parts = numbers
            .split('.')
            .map(WholeNumber::written_as)
            .collect::<Option<Vec<_>>>()
            .ok_or(NugetVersionFault::PartNotANumber)?;
        if parts.len() > MOST_PARTS {
            return Err(NugetVersionFault::MoreThanFourParts);
        }
        while parts.pop_if(|part| part.is_zero()).is_some() {}
        let stage = match labels {
            None => Stage::Release,
            Some(labels) => labels
                .split('.')
                .map(Label::written_as)
                .collect::<Option<_>>()
                .map(Stage::PreRelease)
                .ok_or(NugetVersionFault::UnreadablePreRelease)?,
        };

        Ok(Self {
            parts_to_the_last_nonzero: parts,
            stage,
        })
    }
}

impl PartialEq for DotnetToolVersion {
    fn eq(&self, other: &Self) -> bool {
        self.precedence == other.precedence
    }
}

impl Eq for DotnetToolVersion {}

impl PartialOrd for DotnetToolVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DotnetToolVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.precedence.cmp(&other.precedence)
    }
}

impl Hash for DotnetToolVersion {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.precedence.hash(state);
    }
}

impl TryFrom<&str> for DotnetToolVersion {
    type Error = NotANugetVersion;

    fn try_from(stated: &str) -> Result<Self, Self::Error> {
        match Precedence::of(stated) {
            Ok(precedence) => Ok(Self {
                stated: stated.to_owned(),
                precedence,
            }),
            Err(reason) => Err(NotANugetVersion {
                stated: stated.to_owned(),
                reason,
            }),
        }
    }
}

impl std::str::FromStr for DotnetToolVersion {
    type Err = NotANugetVersion;

    fn from_str(stated: &str) -> Result<Self, Self::Err> {
        Self::try_from(stated)
    }
}

impl Display for DotnetToolVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.stated)
    }
}

impl Serialize for DotnetToolVersion {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.stated)
    }
}

impl<'de> Deserialize<'de> for DotnetToolVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stated = String::deserialize(deserializer)?;
        Self::try_from(stated.as_str()).map_err(serde::de::Error::custom)
    }
}

const NUGET_VERSION_PATTERN: &str = concat!(
    r"^[0-9]+(\.[0-9]+){0,3}",
    r"(-(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)",
    r"(\.(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?",
    r"(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$",
);

impl JsonSchema for DotnetToolVersion {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "DotnetToolVersion".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::DotnetToolVersion").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": NUGET_VERSION_PATTERN,
            "description": "The exact version dotnet installs the tool at, written as NuGet \
                            writes it: one to four numbers, such as 5.0.0 or 11.3.0.10298, and \
                            an optional pre-release label. Anything else is refused.",
        })
    }
}

#[cfg(test)]
#[path = "dotnet_tool_version/tests.rs"]
mod tests;
