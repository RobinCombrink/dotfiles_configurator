pub use git_names::Commit as GitCommit;

use {
    schemars::JsonSchema,
    serde::{Deserialize, Serialize},
    std::fmt::Display,
};

macro_rules! compared_without_case {
    ($name:ident) => {
        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.0.to_lowercase() == other.0.to_lowercase()
            }
        }

        impl Eq for $name {}

        impl PartialOrd for $name {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Ord for $name {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.0.to_lowercase().cmp(&other.0.to_lowercase())
            }
        }

        impl std::hash::Hash for $name {
            fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
                self.0.to_lowercase().hash(state);
            }
        }
    };
}

macro_rules! name {
    ($(#[$documentation:meta])* $name:ident) => {
        text!(
            #[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
            $(#[$documentation])*
            $name
        );
    };
}

macro_rules! text {
    ($(#[$documentation:meta])* $name:ident) => {
        #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
        $(#[$documentation])*
        #[serde(transparent)]
        #[repr(transparent)]
        pub struct $name(String);

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

name!(
    #[schemars(
        description = "A repository's own name, which is also the name of the directory it is \
                       cloned into."
    )]
    RepositoryName
);

name!(
    /// The document a configuration was read out of, as a person is told it when two of them
    /// disagree.
    ///
    /// ```
    /// # use {configuration::ConfigurationName, std::path::Path};
    /// let path = Path::new("/config/personal.dotconfig.json");
    ///
    /// assert_eq!(
    ///     ConfigurationName::from(path).to_string(),
    ///     path.display().to_string()
    /// );
    /// ```
    ConfigurationName
);

impl From<&std::path::Path> for ConfigurationName {
    fn from(path: &std::path::Path) -> Self {
        Self(path.display().to_string())
    }
}

name!(
    #[schemars(description = "The name an application is known by.")]
    ApplicationName
);

pub use cargo_names::{BinaryName, PackageName};

name!(
    #[schemars(
        description = "The cargo profile a workspace's members are built with. The workspace's \
                       own Cargo.toml defines every profile but cargo's own, and release is \
                       built with where none is named."
    )]
    BuildProfile
);

impl Default for BuildProfile {
    fn default() -> Self {
        Self("release".to_owned())
    }
}

name!(
    #[schemars(description = "The identifier winget knows a package by.")]
    WingetPackageId
);

name!(
    #[schemars(
        description = "A version written as winget reports it, such as 2025.1.2.11, and compared \
                       whole rather than read as a semantic version."
    )]
    WingetVersion
);

/// The one version of a registry crate a configuration pins, which is never a requirement that
/// leaves Cargo to pick among several.
///
/// ```
/// # use configuration::CrateVersion;
/// assert!(CrateVersion::try_from("27.1.0").is_ok());
/// assert!(CrateVersion::try_from("^27").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct CrateVersion(semver::Version);

impl TryFrom<&str> for CrateVersion {
    type Error = String;

    fn try_from(stated: &str) -> Result<Self, Self::Error> {
        semver::Version::parse(stated).map(Self).map_err(|reason| {
            format!(
                "\"{stated}\" is not an exact version ({reason}); a crate is pinned to one \
                 version written as MAJOR.MINOR.PATCH, never to a requirement Cargo would choose \
                 a version within"
            )
        })
    }
}

impl std::str::FromStr for CrateVersion {
    type Err = String;

    fn from_str(stated: &str) -> Result<Self, Self::Err> {
        Self::try_from(stated)
    }
}

impl From<semver::Version> for CrateVersion {
    fn from(version: semver::Version) -> Self {
        Self(version)
    }
}

impl Display for CrateVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, formatter)
    }
}

impl Serialize for CrateVersion {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for CrateVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stated = String::deserialize(deserializer)?;
        Self::try_from(stated.as_str()).map_err(serde::de::Error::custom)
    }
}

const SEMANTIC_VERSION_PATTERN: &str = concat!(
    r"^(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}",
    r"(-(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)",
    r"(\.(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?",
    r"(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$",
);

impl JsonSchema for CrateVersion {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CrateVersion".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::CrateVersion").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": SEMANTIC_VERSION_PATTERN,
            "description": "The exact version Cargo installs the crate at, written as \
                            MAJOR.MINOR.PATCH. A requirement such as ^27 is refused.",
        })
    }
}

name!(
    #[schemars(
        description = "The name a Python package is published under, which uv also knows the \
                       tool it installs by."
    )]
    UvToolName
);

impl UvToolName {
    /// Whether uv reports this tool under the name it lists, comparing both in the normalised
    /// form a Python package index compares names in.
    ///
    /// ```
    /// # use configuration::UvToolName;
    /// assert!(UvToolName::from("Serena_Agent").is_listed_as("serena-agent"));
    /// assert!(!UvToolName::from("serena").is_listed_as("serena-agent"));
    /// ```
    pub fn is_listed_as(&self, listed: &str) -> bool {
        normalised_package_name(&self.0) == normalised_package_name(listed)
    }
}

fn normalised_package_name(name: &str) -> String {
    name.split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

name!(UvToolVersion);

text!(
    #[schemars(
        description = "The NuGet package id a .NET global tool is published under, compared \
                       without regard to case as NuGet compares ids."
    )]
    DotnetToolId
);

compared_without_case!(DotnetToolId);

impl DotnetToolId {
    /// Whether dotnet names this tool by the id it lists, which it may spell in another case.
    ///
    /// ```
    /// # use configuration::DotnetToolId;
    /// assert!(DotnetToolId::from("Dotnet-Stryker").is_listed_as("dotnet-stryker"));
    /// assert!(!DotnetToolId::from("csharp-ls").is_listed_as("csharp-ls-vs"));
    /// ```
    pub fn is_listed_as(&self, listed: &str) -> bool {
        self.0.eq_ignore_ascii_case(listed)
    }
}

/// The one version of a .NET global tool a configuration pins, or the version dotnet reports one
/// installed or published at, ordered as versions written as MAJOR.MINOR.PATCH are ordered.
///
/// ```
/// # use configuration::DotnetToolVersion;
/// assert!(DotnetToolVersion::try_from("5.0.0").is_ok());
/// assert!(DotnetToolVersion::try_from("5.0").is_err());
/// assert!(
///     DotnetToolVersion::try_from("0.28.0").unwrap()
///         < DotnetToolVersion::try_from("0.29.0").unwrap()
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct DotnetToolVersion(semver::Version);

impl TryFrom<&str> for DotnetToolVersion {
    type Error = String;

    fn try_from(stated: &str) -> Result<Self, Self::Error> {
        semver::Version::parse(stated).map(Self).map_err(|reason| {
            format!(
                "\"{stated}\" is not an exact version ({reason}); a .NET tool is pinned to one \
                 version written as MAJOR.MINOR.PATCH"
            )
        })
    }
}

impl std::str::FromStr for DotnetToolVersion {
    type Err = String;

    fn from_str(stated: &str) -> Result<Self, Self::Err> {
        Self::try_from(stated)
    }
}

impl Display for DotnetToolVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, formatter)
    }
}

impl Serialize for DotnetToolVersion {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for DotnetToolVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stated = String::deserialize(deserializer)?;
        Self::try_from(stated.as_str()).map_err(serde::de::Error::custom)
    }
}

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
            "pattern": r"^\d+\.\d+\.\d+([-+].+)?$",
            "description": "The exact version dotnet installs the tool at, written as \
                            MAJOR.MINOR.PATCH. A version that does not parse is refused.",
        })
    }
}

/// A numbered release of the Flutter SDK, which is neither a channel nor a pre-release of one.
///
/// ```
/// # use configuration::FlutterVersion;
/// assert!(FlutterVersion::try_from("3.50.4").is_ok());
/// assert!(FlutterVersion::try_from("stable").is_err());
/// assert!(FlutterVersion::try_from("3.50").is_err());
/// assert!(FlutterVersion::try_from("3.52.0-0.2.pre").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FlutterVersion(semver::Version);

impl TryFrom<&str> for FlutterVersion {
    type Error = String;

    fn try_from(stated: &str) -> Result<Self, Self::Error> {
        let refused = |reason: &dyn Display| {
            format!(
                "\"{stated}\" is not an exact version ({reason}); the Flutter SDK is pinned to \
                 one release written as MAJOR.MINOR.PATCH"
            )
        };
        let version = semver::Version::parse(stated).map_err(|reason| refused(&reason))?;
        match version.pre.is_empty() && version.build.is_empty() {
            true => Ok(Self(version)),
            false => Err(refused(&"it names more than a release's three numbers")),
        }
    }
}

impl std::str::FromStr for FlutterVersion {
    type Err = String;

    fn from_str(stated: &str) -> Result<Self, Self::Err> {
        Self::try_from(stated)
    }
}

impl Display for FlutterVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, formatter)
    }
}

impl Serialize for FlutterVersion {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for FlutterVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stated = String::deserialize(deserializer)?;
        Self::try_from(stated.as_str()).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for FlutterVersion {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "FlutterVersion".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::FlutterVersion").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": r"^(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}$",
            "description": "The release of the Flutter SDK fvm installs, written as \
                            MAJOR.MINOR.PATCH. A channel name, or anything else that is not \
                            one release, is refused.",
        })
    }
}

name!(
    #[schemars(
        description = "The Python interpreter uv builds a tool's environment with when it first \
                       installs it, in any form `uv tool install --python` accepts."
    )]
    PythonInterpreter
);

name!(
    #[schemars(
        description = "The name a Dart package declares in its pubspec, which dart install also \
                       names its bundle by."
    )]
    DartPackageName
);

name!(
    #[schemars(
        description = "The URL of a git repository, compared as written with the URL pub \
                       records for it."
    )]
    GitRemoteUrl
);

name!(
    #[schemars(
        description = "The directory within a git repository a package sits in, written with \
                       forward slashes as pub records it."
    )]
    RepositorySubdirectory
);

name!(GitReferenceName);

name!(
    #[schemars(description = "The name Claude Code holds an MCP server under.")]
    McpServerName
);

name!(VariableValue);

impl VariableValue {
    /// Whether the value names another variable rather than spelling its content out, which
    /// decides how it has to be stored: written as a literal, the reference is discarded
    /// permanently.
    ///
    /// ```
    /// # use configuration::VariableValue;
    /// assert!(VariableValue::from("%USERPROFILE%\\bin").carries_a_reference());
    /// assert!(!VariableValue::from("nvim").carries_a_reference());
    /// ```
    pub fn carries_a_reference(&self) -> bool {
        self.0.contains(REFERENCE_MARKER)
    }
}

const REFERENCE_MARKER: char = '%';

/// The name of a variable a configuration may set, which is every name except the one the search
/// path entry shape owns. Setting that one would replace a value whose desired state is membership
/// with a value of its own, so it is refused where a name is made rather than where one is used.
///
/// ```
/// # use configuration::VariableName;
/// assert!(VariableName::try_from("EDITOR").is_ok());
/// assert!(VariableName::try_from("Path").is_err());
/// assert!(VariableName::try_from("pAtH").is_err());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[repr(transparent)]
pub struct VariableName(String);

compared_without_case!(VariableName);

pub const SEARCH_PATH_NAME: &str = "Path";

impl TryFrom<String> for VariableName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.trim().is_empty() {
            return Err("a variable is named, and \"\" is not a name".to_owned());
        }
        if name.eq_ignore_ascii_case(SEARCH_PATH_NAME) {
            return Err(format!(
                "{name} is the search path, whose desired state is membership rather than a whole \
                 value. Declare a search path entry instead of a variable."
            ));
        }

        Ok(Self(name))
    }
}

impl TryFrom<&str> for VariableName {
    type Error = String;

    fn try_from(name: &str) -> Result<Self, Self::Error> {
        Self::try_from(name.to_owned())
    }
}

impl std::str::FromStr for VariableName {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::try_from(name)
    }
}

impl Display for VariableName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for VariableName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<VariableName> for String {
    fn from(name: VariableName) -> Self {
        name.0
    }
}

impl JsonSchema for VariableName {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "VariableName".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::VariableName").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": r"\S",
            "not": { "pattern": "^[Pp][Aa][Tt][Hh]$" },
            "description": "The name of a variable to set. Every name except Path, which a search \
                            path entry declares instead.",
        })
    }
}

#[cfg(test)]
#[path = "names/tests.rs"]
mod tests;
