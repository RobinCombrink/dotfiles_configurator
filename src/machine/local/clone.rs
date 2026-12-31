use {
    crate::machine::clone_reading::CloneReadFailure,
    git_reading::{Repository, Unreadable},
    git2::{FetchOptions, build::RepoBuilder},
    std::{
        fs,
        io::ErrorKind,
        path::{Path, PathBuf},
    },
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

pub fn make(
    url: &str,
    clone_directory: &Path,
    fetch_options: FetchOptions<'_>,
) -> Result<(), git2::Error> {
    let created_by_the_clone = outermost_absent(clone_directory);
    RepoBuilder::new()
        .fetch_options(fetch_options)
        .clone(url, clone_directory)
        .map(|_| ())
        .inspect_err(|_| {
            if let Some(created) = created_by_the_clone {
                let _ = fs::remove_dir_all(created);
            }
        })
}

fn outermost_absent(clone_directory: &Path) -> Option<PathBuf> {
    [clone_directory.to_path_buf(), clone_directory.join(".git")]
        .into_iter()
        .find(|path| {
            path.symlink_metadata()
                .is_err_and(|error| error.kind() == ErrorKind::NotFound)
        })
}
