use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::EstateName;

/// ```
/// use std::path::PathBuf;
///
/// use machine_manifest_document::RepositoriesRoot;
///
/// assert!(RepositoriesRoot::try_from(PathBuf::from("/repositories")).is_ok());
/// assert!(RepositoriesRoot::try_from(PathBuf::from("repositories")).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
#[repr(transparent)]
pub struct RepositoriesRoot(PathBuf);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "the directory {} is not rooted: a relative directory means a different place to each tool \
     that reads it",
    .0.display()
)]
pub struct NotRooted(pub PathBuf);

impl TryFrom<PathBuf> for RepositoriesRoot {
    type Error = NotRooted;

    fn try_from(directory: PathBuf) -> Result<Self, Self::Error> {
        if !directory.has_root() {
            return Err(NotRooted(directory));
        }
        Ok(Self(directory))
    }
}

impl RepositoriesRoot {
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn estate_root(&self, estate: &EstateName) -> PathBuf {
        self.0.join(estate.as_str())
    }
}

impl<'de> Deserialize<'de> for RepositoriesRoot {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        let directory = PathBuf::deserialize(deserializer)?;
        Self::try_from(directory).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for RepositoriesRoot {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "RepositoriesRoot".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::RepositoriesRoot").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "description": "The directory every estate's tree sits in, rooted at a filesystem \
                            root: an estate's tree is this directory joined with the estate's \
                            name, and discovery starts here.",
        })
    }
}

#[cfg(test)]
mod tests;
