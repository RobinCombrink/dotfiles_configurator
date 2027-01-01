use {
    crate::machine::clone_reading::CloneReadFailure,
    git_reading::{Repository, Unreadable},
    std::path::Path,
};

pub fn opened(clone_directory: &Path) -> Result<Repository, Unreadable> {
    Repository::open_at(clone_directory)
}

pub fn opened_if_cloned(clone_directory: &Path) -> Result<Option<Repository>, Unreadable> {
    match clone_directory.join(".git").try_exists() {
        Ok(false) => Ok(None),
        Ok(true) | Err(_) => opened(clone_directory).map(Some),
    }
}

pub fn is_shallow(clone_directory: &Path) -> Result<bool, CloneReadFailure> {
    opened(clone_directory)
        .and_then(|clone| clone.is_shallow())
        .map_err(|error| CloneReadFailure::Unopened {
            clone: clone_directory.to_path_buf(),
            error,
        })
}
