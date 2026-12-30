use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer};

use crate::NotRooted;

#[derive(Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct RepositoriesDirectory(PathBuf);

impl TryFrom<PathBuf> for RepositoriesDirectory {
    type Error = NotRooted;

    fn try_from(directory: PathBuf) -> Result<Self, Self::Error> {
        if !directory.has_root() {
            return Err(NotRooted(directory));
        }
        Ok(Self(directory))
    }
}

impl RepositoriesDirectory {
    pub(crate) fn as_path(&self) -> &Path {
        &self.0
    }
}

impl<'de> Deserialize<'de> for RepositoriesDirectory {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        let directory = PathBuf::deserialize(deserializer)?;
        Self::try_from(directory).map_err(serde::de::Error::custom)
    }
}
