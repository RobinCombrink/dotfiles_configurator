use {
    crate::{
        dotnet_tool_version::DotnetToolVersion,
        names::{CrateVersion, UvToolVersion, WingetVersion},
        requirement::Tool,
    },
    schemars::JsonSchema,
    serde::{Serialize, de::DeserializeOwned},
    std::fmt::{Debug, Display},
};

/// A version as one package manager writes it, which names the manager and where that manager's
/// packages are published. A version whose order this program decides also implements [`Ord`].
///
/// ```
/// # use configuration::{DotnetToolVersion, PackageVersion, Tool};
/// assert_eq!(DotnetToolVersion::MANAGER, Tool::Dotnet);
/// assert_eq!(DotnetToolVersion::PUBLISHED_AT, "NuGet");
/// ```
pub trait PackageVersion:
    Debug
    + Clone
    + Eq
    + Display
    + for<'text> TryFrom<&'text str>
    + Serialize
    + DeserializeOwned
    + JsonSchema
{
    const MANAGER: Tool;
    const PUBLISHED_AT: &'static str;
}

impl PackageVersion for CrateVersion {
    const MANAGER: Tool = Tool::Cargo;
    const PUBLISHED_AT: &'static str = "crates.io";
}

impl PackageVersion for DotnetToolVersion {
    const MANAGER: Tool = Tool::Dotnet;
    const PUBLISHED_AT: &'static str = "NuGet";
}

impl PackageVersion for UvToolVersion {
    const MANAGER: Tool = Tool::Uv;
    const PUBLISHED_AT: &'static str = "the package index uv resolves from";
}

impl PackageVersion for WingetVersion {
    const MANAGER: Tool = Tool::Winget;
    const PUBLISHED_AT: &'static str = "winget";
}
