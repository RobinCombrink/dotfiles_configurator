use {git_reading::Unreadable, std::path::PathBuf};

#[derive(Debug, Clone, thiserror::Error)]
pub enum CloneReadFailure {
    #[error("Could not open the clone at {clone}: {error}")]
    Unopened {
        clone: PathBuf,
        #[source]
        error: Unreadable,
    },
}
