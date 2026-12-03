use std::io;
use std::path::PathBuf;

use serde::de::DeserializeOwned;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Misfit {
    pub field: String,
    pub cause: String,
}

pub fn decoded<Output: DeserializeOwned>(text: &str) -> Result<Output, Misfit> {
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let output = serde_path_to_error::deserialize(&mut deserializer).map_err(|error| Misfit {
        field: error.path().to_string(),
        cause: error.into_inner().to_string(),
    })?;
    deserializer.end().map_err(|cause| Misfit {
        field: ".".to_owned(),
        cause: cause.to_string(),
    })?;
    Ok(output)
}

#[derive(Debug, thiserror::Error)]
pub enum Unread {
    #[error("{} is not there", .path.display())]
    Absent { path: PathBuf },
    #[error("{} could not be read: {source}", .path.display())]
    Unreadable { path: PathBuf, source: io::Error },
    #[error(
        "{} does not fit its schema at field `{}`: {}",
        .path.display(),
        .misfit.field,
        .misfit.cause
    )]
    Malformed { path: PathBuf, misfit: Misfit },
}

/// ```
/// #[derive(Debug, serde::Deserialize)]
/// struct Ledger {
///     entries: Vec<String>,
/// }
///
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let ledger = directory.path().join("ledger.json");
///
/// let absent = persisted_file::read::<Ledger>(ledger.clone()).expect_err("no ledger yet");
/// let persisted_file::Unread::Absent { .. } = absent else {
///     panic!("a ledger that is not there was reported as {absent}");
/// };
///
/// std::fs::write(&ledger, r#"{ "entries": 7 }"#).expect("the ledger is written");
/// let malformed = persisted_file::read::<Ledger>(ledger.clone()).expect_err("7 is no list");
/// assert!(malformed.to_string().contains("at field `entries`"));
///
/// std::fs::write(&ledger, r#"{ "entries": ["a"] }"#).expect("the ledger is written");
/// assert_eq!(persisted_file::read::<Ledger>(ledger).expect("a ledger").entries, ["a"]);
/// ```
pub fn read<Output: DeserializeOwned>(path: PathBuf) -> Result<Output, Unread> {
    let text = match crate::read_if_present(&path) {
        Ok(Some(text)) => text,
        Ok(None) => return Err(Unread::Absent { path }),
        Err(source) => return Err(Unread::Unreadable { path, source }),
    };
    decoded(&text).map_err(|misfit| Unread::Malformed { path, misfit })
}

#[cfg(feature = "schema")]
pub fn rendered_schema<Configuration: schemars::JsonSchema>() -> String {
    let schema = schemars::schema_for!(Configuration);
    let mut rendered =
        serde_json::to_string_pretty(&schema).expect("a schema always renders as JSON");
    rendered.push('\n');
    rendered
}

#[cfg(test)]
mod tests;
