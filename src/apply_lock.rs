use {
    persisted_file::{Held, Lock, Store, Tried, Unacquirable},
    std::path::Path,
};

// ADR 0060
#[derive(Debug)]
#[must_use = "an apply runs alone only while it holds this"]
pub struct ApplyLock {
    _held: Held<Store>,
}

#[derive(Debug, thiserror::Error)]
pub enum Untaken {
    #[error("another apply is running")]
    AnotherApplyIsRunning,
    #[error(transparent)]
    Unacquirable(#[from] Unacquirable),
}

impl ApplyLock {
    pub fn taken(tool_directory: &Path) -> Result<Self, Untaken> {
        match Lock::beside(&tool_directory.join("apply")).try_hold()? {
            Tried::Held(held) => Ok(Self { _held: held }),
            Tried::Contended(_) => Err(Untaken::AnotherApplyIsRunning),
        }
    }
}
