use std::path::{Path, PathBuf};

/// ```
/// use repository_file::repository_file;
///
/// let manifest = std::fs::read_to_string(repository_file!("Cargo.toml")).unwrap();
///
/// assert!(manifest.contains("[workspace]"));
/// ```
#[macro_export]
macro_rules! repository_file {
    ($path:expr) => {
        $crate::beneath_the_repository_of(env!("CARGO_MANIFEST_DIR"), $path)
    };
}

#[doc(hidden)]
pub fn beneath_the_repository_of(manifest_directory: &str, path: &'static str) -> PathBuf {
    Path::new(manifest_directory).join("../..").join(path)
}
