use serde::{Deserialize, Serialize};
use strum::VariantArray;

use crate::label_spelling::spelled_as_serialized;

/// ```
/// use std::str::FromStr;
///
/// use machine_manifest_document::Host;
///
/// assert_eq!(Host::from_str("cloud"), Ok(Host::Cloud));
/// assert_eq!(Host::Workstation.to_string(), "workstation");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, VariantArray,
)]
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

spelled_as_serialized!(Host);

#[cfg(test)]
mod tests;
