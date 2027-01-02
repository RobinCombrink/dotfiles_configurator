#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod decoding;
mod holder;
pub mod json_lines;
mod lock;

use std::io::{self, Write};
use std::path::Path;

#[cfg(feature = "schema")]
pub use decoding::rendered_schema;
pub use decoding::{Misfit, Unread, decoded, read};
pub use holder::{Holder, HolderProcess, Holding, RecordedHolder};
pub use lock::{
    Change, Contended, Held, Lock, Recorded, Section, Store, Tried, Unacquirable, UpdateRefused,
};

/// ```
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let marks = directory.path().join("marks").join("session-start-marks.json");
///
/// persisted_file::write_atomically(&marks, "[]").expect("the marks are written");
///
/// assert_eq!(std::fs::read_to_string(&marks).expect("the marks"), "[]");
/// ```
pub fn write_atomically(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(directory)?;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(contents.as_ref())?;
    temporary.as_file().sync_all()?;
    let kept = temporary
        .into_temp_path()
        .keep()
        .map_err(|unkept| unkept.error)?;
    #[expect(
        clippy::disallowed_methods,
        reason = "write_atomically is the one atomic replace; it renames rather than persists, \
                  for the Windows contention its README measures"
    )]
    let replaced = std::fs::rename(&kept, path);
    replaced.inspect_err(|_| {
        let _ = std::fs::remove_file(&kept);
    })
}

/// ```
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let ledger = directory.path().join("ledger.json");
///
/// assert_eq!(persisted_file::read_if_present(&ledger).expect("absence is not a failure"), None);
///
/// std::fs::write(&ledger, "{}").expect("the ledger is written");
/// assert_eq!(
///     persisted_file::read_if_present(&ledger).expect("a written ledger reads"),
///     Some("{}".to_owned())
/// );
/// ```
pub fn read_if_present(path: &Path) -> io::Result<Option<String>> {
    present(std::fs::read_to_string(path))
}

pub fn read_bytes_if_present(path: &Path) -> io::Result<Option<Vec<u8>>> {
    present(std::fs::read(path))
}

/// ```
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let absent = directory.path().join("absent");
///
/// let found = persisted_file::present(std::fs::metadata(&absent));
///
/// assert!(found.expect("absence is not a failure").is_none());
/// ```
pub fn present<Content>(read: io::Result<Content>) -> io::Result<Option<Content>> {
    match read {
        Ok(content) => Ok(Some(content)),
        Err(absent) if absent.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(unreadable) => Err(unreadable),
    }
}

#[cfg(test)]
mod seeders;

#[cfg(test)]
mod tests;
