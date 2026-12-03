use std::fmt;
use std::path::{Path, PathBuf};

use crate::git_environment::git_in;
use crate::{Answered, CouldNotAsk, NotText, Refused};

/// The git directory every worktree of one repository shares, as git names it.
/// [`git_common_directory`] is its only constructor.
///
/// ```compile_fail
/// let forged = child_answer::common_directory::CommonDirectory(std::path::PathBuf::new());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommonDirectory(PathBuf);

impl CommonDirectory {
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

#[derive(Debug)]
pub enum Unlocated {
    CouldNotAsk(CouldNotAsk),
    Refused(Refused),
    NotText(NotText),
}

impl fmt::Display for Unlocated {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unlocated::CouldNotAsk(could_not_ask) => could_not_ask.fmt(formatter),
            Unlocated::Refused(refused) => refused.fmt(formatter),
            Unlocated::NotText(not_text) => not_text.fmt(formatter),
        }
    }
}

impl std::error::Error for Unlocated {}

/// ```
/// use child_answer::common_directory::git_common_directory;
///
/// let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
///
/// let common = git_common_directory(here).expect("this checkout has a common git directory");
///
/// assert!(common.as_path().is_absolute());
/// ```
pub fn git_common_directory(worktree: &Path) -> Result<CommonDirectory, Unlocated> {
    let answered = git_in(
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map_err(Unlocated::CouldNotAsk)?;
    located_by(answered)
}

fn located_by(answered: Answered) -> Result<CommonDirectory, Unlocated> {
    let answered = answered.required().map_err(Unlocated::Refused)?;
    let said = answered.said().map_err(Unlocated::NotText)?;
    Ok(CommonDirectory(PathBuf::from(
        said.trim_end_matches(['\r', '\n']),
    )))
}

#[cfg(test)]
mod tests;
