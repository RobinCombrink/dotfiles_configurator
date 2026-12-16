#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod estates;
mod generation;
mod host;
mod machine_class;
mod repositories_root;
mod slots_per_bank;
pub mod v1;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use estates::{Account, EstateName, Estates, EstatesRefused, NotAnEstateName};
pub use generation::{EitherGeneration, GenerationRefused};
pub use host::Host;
pub use machine_class::MachineClass;
pub use repositories_root::{NotRooted, RepositoriesRoot};
pub use slots_per_bank::{SlotsPerBank, UnsupportedSlotsPerBank};

pub const MANIFEST_DIRECTORY: &str = ".dotconfig";
pub const MANIFEST_FILE: &str = "machine.json";

const VERSION: u64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineManifest {
    pub labels: Labels,
    pub configuration_sources: Vec<RecordedSource>,
    pub repositories_root: RepositoriesRoot,
    pub estates: Vec<EstateName>,
    pub slots_per_bank: SlotsPerBank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Labels {
    pub class: MachineClass,
    pub host: Host,
}

/// ```
/// use std::path::Path;
///
/// use machine_manifest_document::MachineManifest;
///
/// assert_eq!(
///     MachineManifest::path_within(Path::new("/home/alice")),
///     Path::new("/home/alice").join(".dotconfig").join("machine.json")
/// );
/// ```
impl MachineManifest {
    pub fn path_within(home_directory: &Path) -> PathBuf {
        home_directory.join(MANIFEST_DIRECTORY).join(MANIFEST_FILE)
    }
}

#[derive(Serialize)]
struct Written<'manifest> {
    version: u64,
    labels: &'manifest Labels,
    configuration_sources: &'manifest [RecordedSource],
    repositories_root: &'manifest RepositoriesRoot,
    estates: &'manifest [EstateName],
    slots_per_bank: SlotsPerBank,
}

#[derive(Deserialize)]
struct Declared {
    version: u64,
    labels: Labels,
    configuration_sources: Vec<RecordedSource>,
    repositories_root: RepositoriesRoot,
    estates: Vec<EstateName>,
    slots_per_bank: SlotsPerBank,
}

impl Serialize for MachineManifest {
    fn serialize<Output: serde::Serializer>(
        &self,
        serializer: Output,
    ) -> Result<Output::Ok, Output::Error> {
        Written {
            version: VERSION,
            labels: &self.labels,
            configuration_sources: &self.configuration_sources,
            repositories_root: &self.repositories_root,
            estates: &self.estates,
            slots_per_bank: self.slots_per_bank,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MachineManifest {
    fn deserialize<Input: serde::Deserializer<'de>>(
        deserializer: Input,
    ) -> Result<Self, Input::Error> {
        let declared = Declared::deserialize(deserializer)?;
        if declared.version != VERSION {
            return Err(serde::de::Error::custom(format!(
                "the manifest is version {}, and this document reads version {VERSION}",
                declared.version
            )));
        }
        Ok(Self {
            labels: declared.labels,
            configuration_sources: declared.configuration_sources,
            repositories_root: declared.repositories_root,
            estates: declared.estates,
            slots_per_bank: declared.slots_per_bank,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
#[repr(transparent)]
pub struct RecordedSource(String);

impl RecordedSource {
    pub fn as_written(&self) -> &str {
        &self.0
    }
}

impl From<String> for RecordedSource {
    fn from(written: String) -> Self {
        Self(written)
    }
}

#[cfg(test)]
mod tests;
