use std::{fmt, path::PathBuf};

use github_owner::Owner;
use persisted_file::{Misfit, Unread};
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, MapAccess, Visitor},
};

use crate::Account;

/// What an estate's `estate.json` says about reaching GitHub: the owners its `owners` object
/// keys, and its `account`. Every other member, and the value each owner keys, is the estate
/// tool's to read and is passed over here.
///
/// ```
/// use estates::EstateFile;
///
/// let file = EstateFile::decoded(
///     r#"{ "owners": { "sample-person": { "tracker": "github" } },
///          "account": "Sample-Person", "markdown_width": 100 }"#,
/// )
/// .expect("an estate.json");
///
/// assert_eq!(file.account().as_declared(), "Sample-Person");
/// assert_eq!(file.owners().len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EstateFile {
    owners: OwnerKeys,
    account: Account,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OwnerKeys(Vec<Owner>);

impl EstateFile {
    pub fn decoded(text: &str) -> Result<Self, Misfit> {
        persisted_file::decoded(text)
    }

    pub fn read(path: PathBuf) -> Result<Self, Unread> {
        persisted_file::read(path)
    }

    pub fn owners(&self) -> &[Owner] {
        &self.owners.0
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn into_parts(self) -> (Vec<Owner>, Account) {
        (self.owners.0, self.account)
    }
}

impl<'de> Deserialize<'de> for OwnerKeys {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        deserializer.deserialize_map(EveryOwnerKey)
    }
}

struct EveryOwnerKey;

impl<'de> Visitor<'de> for EveryOwnerKey {
    type Value = OwnerKeys;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object keyed by the estate's owners")
    }

    fn visit_map<Entries: MapAccess<'de>>(
        self,
        mut entries: Entries,
    ) -> Result<Self::Value, Entries::Error> {
        let mut owners = Vec::new();
        while let Some((owner, IgnoredAny)) = entries.next_entry::<Owner, IgnoredAny>()? {
            owners.push(owner);
        }
        Ok(OwnerKeys(owners))
    }
}

#[cfg(test)]
mod tests;
