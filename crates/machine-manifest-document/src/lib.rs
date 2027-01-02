#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod estate_name;
mod generation;
mod host;
mod label_spelling;
mod machine_class;
mod member_hosts;
mod repositories_root;
mod slots_per_bank;
pub mod v1;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use estate_name::{EstateName, NotAnEstateName};
pub use generation::{EitherGeneration, GenerationRefused};
pub use host::Host;
pub use machine_class::MachineClass;
pub use member_hosts::{ConfiguratorTable, ListedHosts, MemberHosts, MemberMetadata, NoHostListed};
pub use repositories_root::{NotRooted, RepositoriesRoot};
pub use slots_per_bank::{SlotsPerBank, UnsupportedSlotsPerBank};

pub const MANIFEST_DIRECTORY: &str = ".dotconfig";
pub const MANIFEST_FILE: &str = "machine.json";
pub const ESTATES_DIRECTORY: &str = "estates";
pub const ESTATE_FILE: &str = "estate.json";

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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schema",
    schemars(
        title = "Machine manifest",
        description = "What dotfiles_configurator apply records about this machine, for the tools \
                       that read it."
    )
)]
struct Written<'manifest> {
    #[cfg_attr(feature = "schema", schemars(schema_with = "version_schema"))]
    version: u64,
    labels: &'manifest Labels,
    #[cfg_attr(
        feature = "schema",
        schemars(
            description = "The configuration sources the run that wrote this manifest was given, \
                           as it was given them."
        )
    )]
    configuration_sources: &'manifest [RecordedSource],
    repositories_root: &'manifest RepositoriesRoot,
    #[cfg_attr(
        feature = "schema",
        schemars(description = "The names of the estates this machine carries.")
    )]
    estates: &'manifest [EstateName],
    slots_per_bank: SlotsPerBank,
}

#[cfg(feature = "schema")]
fn version_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({ "const": VERSION })
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for MachineManifest {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "MachineManifest".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::MachineManifest").into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        Written::json_schema(generator)
    }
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
