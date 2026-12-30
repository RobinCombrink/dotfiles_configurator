mod estates;
mod repositories_directory;

use serde::Deserialize;

use crate::{MachineClass, RecordedSource, SlotsPerBank};

use estates::Estates;
use repositories_directory::RepositoriesDirectory;

/// A version-1 manifest records no host, and reads forward as a workstation's:
///
/// ```
/// use machine_manifest_document::{Host, v1};
///
/// assert_eq!(v1::HOST, Host::Workstation);
/// ```
pub const HOST: crate::Host = crate::Host::Workstation;

#[derive(Debug, Deserialize)]
pub(crate) struct Document {
    pub(crate) machine: MachineManifest,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MachineManifest {
    pub(crate) repositories_directory_path: RepositoriesDirectory,
    pub(crate) estates: Estates,
    #[serde(default)]
    pub(crate) slots_per_bank: Option<SlotsPerBank>,
    #[serde(flatten)]
    pub(crate) recorded_run: RecordedRun,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct RecordedRun {
    pub(crate) class: MachineClass,
    pub(crate) configuration_sources: Vec<RecordedSource>,
}

#[cfg(test)]
mod tests;
