use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// ```
/// use machine_manifest_document::EstateName;
///
/// assert!(EstateName::try_from("personal").is_ok());
/// assert!(EstateName::try_from("../personal").is_err());
/// assert!(EstateName::try_from("NUL").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct EstateName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotAnEstateName {
    #[error("an estate is named, and \"\" is not a name")]
    Unnamed,
    #[error(
        "{0:?} is not an estate name: an estate names a directory, so its name is letters, digits, \
         '-' and '_' alone"
    )]
    NotNameCharacters(String),
    #[error(
        "{0:?} is not an estate name: Windows reserves it for a device, so no directory can carry it"
    )]
    DeviceName(String),
}

const DEVICE_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}

impl TryFrom<String> for EstateName {
    type Error = NotAnEstateName;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.is_empty() {
            return Err(NotAnEstateName::Unnamed);
        }
        if !name.chars().all(is_name_character) {
            return Err(NotAnEstateName::NotNameCharacters(name));
        }
        if DEVICE_NAMES.contains(&name.to_ascii_lowercase().as_str()) {
            return Err(NotAnEstateName::DeviceName(name));
        }
        Ok(Self(name))
    }
}

impl TryFrom<&str> for EstateName {
    type Error = NotAnEstateName;

    fn try_from(name: &str) -> Result<Self, Self::Error> {
        Self::try_from(name.to_owned())
    }
}

impl std::str::FromStr for EstateName {
    type Err = NotAnEstateName;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::try_from(name)
    }
}

impl EstateName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EstateName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Serialize for EstateName {
    fn serialize<Output: Serializer>(
        &self,
        serializer: Output,
    ) -> Result<Output::Ok, Output::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for EstateName {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        let name = String::deserialize(deserializer)?;
        Self::try_from(name).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for EstateName {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "EstateName".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::EstateName").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[A-Za-z0-9_-]+$",
            "description": "The name of an estate, which also names its directory: letters, \
                            digits, '-' and '_' alone.",
        })
    }
}

#[cfg(test)]
mod tests;
