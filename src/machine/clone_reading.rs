use std::{path::PathBuf, sync::Arc};

#[derive(Debug, Clone, thiserror::Error)]
pub enum CloneReadFailure {
    #[error("Could not open the clone at {clone}: {error}")]
    Unopened {
        clone: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
}
