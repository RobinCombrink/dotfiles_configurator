use serde::{Deserialize, Serialize};
use strum::VariantArray;

use crate::label_spelling::spelled_as_serialized;

/// ```
/// use std::str::FromStr;
///
/// use machine_manifest_document::MachineClass;
///
/// assert_eq!(MachineClass::from_str("work"), Ok(MachineClass::Work));
/// assert_eq!(MachineClass::Personal.to_string(), "personal");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, VariantArray)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schema",
    schemars(description = "The class of machine the run that wrote this manifest applied.")
)]
#[serde(rename_all = "snake_case")]
pub enum MachineClass {
    Personal,
    Work,
}

spelled_as_serialized!(MachineClass);

#[cfg(test)]
mod tests;
