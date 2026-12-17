mod estates;
mod repositories_directory;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{MachineClass, RecordedSource, SlotsPerBank};

pub use estates::{Account, Estates, EstatesRefused};
pub use repositories_directory::RepositoriesDirectory;

/// A version-1 manifest records no host, and reads forward as a workstation's:
///
/// ```
/// use machine_manifest_document::{Host, v1};
///
/// assert_eq!(v1::HOST, Host::Workstation);
/// ```
pub const HOST: crate::Host = crate::Host::Workstation;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schema",
    schemars(
        title = "Machine manifest",
        description = "What dotfiles_configurator apply records about this machine, for the tools \
                       that read it."
    )
)]
pub struct Document {
    pub machine: MachineManifest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineManifest {
    pub repositories_directory_path: RepositoriesDirectory,
    pub estates: Estates,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slots_per_bank: Option<SlotsPerBank>,
    #[serde(flatten)]
    pub recorded_run: RecordedRun,
}

impl MachineManifest {
    pub fn path_within(home_directory: &Path) -> PathBuf {
        crate::MachineManifest::path_within(home_directory)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RecordedRun {
    pub class: MachineClass,
    #[cfg_attr(
        feature = "schema",
        schemars(
            description = "The configuration sources the run that wrote this manifest was given, \
                           as it was given them."
        )
    )]
    pub configuration_sources: Vec<RecordedSource>,
}

#[cfg(test)]
mod tests;
