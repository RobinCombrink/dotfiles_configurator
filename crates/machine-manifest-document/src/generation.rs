use std::path::PathBuf;

use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::Value;

use crate::{Host, Labels, MachineManifest, RepositoriesRoot, SlotsPerBank, VERSION, v1};

const VERSION_FIELD: &str = "version";
const V1_MACHINE_FIELD: &str = "machine";
const V1_SLOTS_PER_BANK: SlotsPerBank = SlotsPerBank::Two;
const V1_HOST: Host = Host::Workstation;

/// ```
/// use machine_manifest_document::{EitherGeneration, Host, MachineManifest};
///
/// let v1 = r#"{"machine": {
///     "repositories_directory_path": "/repositories/Personal",
///     "estates": {},
///     "class": "personal",
///     "configuration_sources": []
/// }}"#;
/// let read = MachineManifest::from(serde_json::from_str::<EitherGeneration>(v1).unwrap());
///
/// assert_eq!(read.labels.host, Host::Workstation);
/// assert_eq!(read.repositories_root.as_path(), std::path::Path::new("/repositories"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EitherGeneration(MachineManifest);

impl From<EitherGeneration> for MachineManifest {
    fn from(read: EitherGeneration) -> Self {
        read.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GenerationRefused {
    #[error(
        "the manifest is version {0}, newer than this reader, which reads versions 1 and {VERSION}"
    )]
    TooNew(u64),
    #[error(
        "the manifest is neither version {VERSION}, naming an integer `{VERSION_FIELD}`, nor \
         version 1, naming a `{V1_MACHINE_FIELD}` object and no integer `{VERSION_FIELD}`"
    )]
    Malformed,
    #[error(
        "the version 1 manifest names the repositories directory {}, which has no rooted \
         directory above it to be the repositories root",
        .0.display()
    )]
    NoRootedParent(PathBuf),
}

impl TryFrom<v1::Document> for MachineManifest {
    type Error = GenerationRefused;

    fn try_from(document: v1::Document) -> Result<Self, Self::Error> {
        let machine = document.machine;
        let directory = machine.repositories_directory_path.as_path();
        let repositories_root = directory
            .parent()
            .and_then(|parent| RepositoriesRoot::try_from(parent.to_path_buf()).ok())
            .ok_or_else(|| GenerationRefused::NoRootedParent(directory.to_path_buf()))?;
        Ok(Self {
            labels: Labels {
                class: machine.recorded_run.class,
                host: V1_HOST,
            },
            configuration_sources: machine.recorded_run.configuration_sources,
            repositories_root,
            estates: machine.estates.names().cloned().collect(),
            slots_per_bank: machine.slots_per_bank.unwrap_or(V1_SLOTS_PER_BANK),
        })
    }
}

#[derive(Debug)]
enum Generation {
    One,
    Two,
}

impl Generation {
    fn of(document: &Value) -> Result<Self, GenerationRefused> {
        match document.get(VERSION_FIELD) {
            Some(Value::Number(version)) if version.is_u64() || version.is_i64() => {
                match version.as_u64() {
                    Some(VERSION) => Ok(Self::Two),
                    Some(newer) if newer > VERSION => Err(GenerationRefused::TooNew(newer)),
                    _ => Err(GenerationRefused::Malformed),
                }
            }
            _ if document.get(V1_MACHINE_FIELD).is_some() => Ok(Self::One),
            _ => Err(GenerationRefused::Malformed),
        }
    }
}

fn decoded<Generation: DeserializeOwned, Refusal: serde::de::Error>(
    document: Value,
) -> Result<Generation, Refusal> {
    serde_path_to_error::deserialize(document).map_err(|misfit| {
        let field = misfit.path().to_string();
        Refusal::custom(format!("at field `{field}`: {}", misfit.into_inner()))
    })
}

impl<'de> Deserialize<'de> for EitherGeneration {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        let document = Value::deserialize(deserializer)?;
        let read = match Generation::of(&document).map_err(serde::de::Error::custom)? {
            Generation::Two => decoded::<MachineManifest, _>(document)?,
            Generation::One => MachineManifest::try_from(decoded::<v1::Document, _>(document)?)
                .map_err(serde::de::Error::custom)?,
        };
        Ok(Self(read))
    }
}

#[cfg(test)]
mod tests;
