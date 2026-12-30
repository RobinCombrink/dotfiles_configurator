use {
    platform::Platform,
    std::path::{Path, PathBuf},
};

// ADR 0025
pub fn repositories_root(platform: Platform, home_directory: &Path) -> PathBuf {
    match platform {
        Platform::Windows => PathBuf::from("C:\\Repositories"),
        Platform::Elsewhere => home_directory.join("Repositories"),
    }
}

#[cfg(test)]
mod tests;
