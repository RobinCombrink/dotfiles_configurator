use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use strum::{EnumIter, IntoEnumIterator};

/// ```
/// use std::str::FromStr;
///
/// use machine_manifest_document::Host;
///
/// assert_eq!(Host::from_str("cloud"), Ok(Host::Cloud));
/// assert_eq!(Host::Workstation.to_string(), "workstation");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, EnumIter)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schema",
    schemars(description = "Where the machine runs: a person's workstation or a cloud container.")
)]
#[serde(rename_all = "snake_case")]
pub enum Host {
    Workstation,
    Cloud,
}

impl Host {
    fn as_written(self) -> &'static str {
        match self {
            Host::Workstation => "workstation",
            Host::Cloud => "cloud",
        }
    }
}

impl fmt::Display for Host {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_written())
    }
}

impl FromStr for Host {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Host::iter()
            .find(|host| host.as_written() == value)
            .ok_or_else(|| {
                let known: Vec<&str> = Host::iter().map(|host| host.as_written()).collect();
                format!(
                    "{value:?} is no host this tool knows; expected one of {}",
                    known.join(", ")
                )
            })
    }
}

#[cfg(test)]
mod tests;
