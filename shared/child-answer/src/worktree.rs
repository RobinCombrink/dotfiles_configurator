use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use git_names::worktree_list::listed_in;
use git_names::{Commit, Revision};

use crate::common_directory::git_common_directory;
use crate::git_environment::git_in;
use crate::revision::{AncestryUnanswered, Unresolved, resolved};
use crate::{CouldNotAsk, NotText, Refused};

/// Why git said nothing usable. A git that ran and exited non-zero answered the question asked
/// of it — "no, this is not a repository" is an answer — while a git that would not launch, or
/// whose answer is not text, left it unanswered (ADR 0082).
///
/// ```
/// use child_answer::worktree::Unanswered;
///
/// let unlaunchable = Unanswered::from(
///     child_answer::ask(&mut child_answer::git_environment::unredirected(
///         "definitely-not-a-real-binary-xyz",
///     ))
///     .unwrap_err(),
/// );
///
/// assert!(unlaunchable.to_string().starts_with("git could not be launched"));
/// ```
#[derive(Debug, thiserror::Error)]
pub enum Unanswered {
    #[error("git exited {}", .0.status())]
    Refused(Refused),
    #[error("git exited zero having said nothing at all")]
    SaidNothing,
    #[error("git could not be launched ({})", .0.cause())]
    Unlaunchable(#[source] CouldNotAsk),
    #[error("git answered bytes that are not text to `git {arguments}` ({not_text})")]
    NotText {
        arguments: String,
        #[source]
        not_text: NotText,
    },
    #[error("git resolved no commit ({cause})")]
    Unresolved {
        #[source]
        cause: Unresolved,
    },
}

impl Unanswered {
    pub fn not_text(arguments: &[&str]) -> impl FnOnce(NotText) -> Unanswered {
        let arguments = arguments.join(" ");
        move |not_text| Unanswered::NotText {
            arguments,
            not_text,
        }
    }
}

impl From<CouldNotAsk> for Unanswered {
    fn from(could_not_ask: CouldNotAsk) -> Self {
        Unanswered::Unlaunchable(could_not_ask)
    }
}

impl From<Refused> for Unanswered {
    fn from(refused: Refused) -> Self {
        Unanswered::Refused(refused)
    }
}

impl From<AncestryUnanswered> for Unanswered {
    fn from(unanswered: AncestryUnanswered) -> Self {
        match unanswered {
            AncestryUnanswered::CouldNotAsk(could_not_ask) => Unanswered::from(could_not_ask),
            AncestryUnanswered::Refused(refused) => Unanswered::from(refused),
        }
    }
}

/// A working tree, or why none was found. A git that answered "not a repository" and a git that
/// would not answer at all are different answers: the first is a folder outside any tree, the
/// second is a question nothing settled (ADR 0082).
///
/// ```
/// use child_answer::worktree::{Discovered, WorktreeRoot};
///
/// let outside_any_repository = tempfile::tempdir().unwrap();
///
/// assert!(matches!(
///     WorktreeRoot::discover(outside_any_repository.path()),
///     Discovered::OutsideTree
/// ));
/// ```
#[derive(Debug)]
pub enum Discovered {
    InTree(WorktreeRoot),
    OutsideTree,
    Unanswered(Unanswered),
}

/// A working tree's root as git reports it — a main checkout's or a linked worktree's. Paths
/// under the git directory come from [`WorktreeRoot::git_path`], which routes them the way git
/// does (ADR 0063).
///
/// ```
/// use child_answer::worktree::{Discovered, WorktreeRoot};
///
/// let outside_any_repository = tempfile::tempdir().unwrap();
///
/// let root = match WorktreeRoot::discover(outside_any_repository.path()) {
///     Discovered::InTree(root) => Some(root),
///     Discovered::OutsideTree | Discovered::Unanswered(_) => None,
/// };
///
/// assert!(root.is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct WorktreeRoot(PathBuf);

/// ```
/// use child_answer::worktree::{NoCheckoutRoot, WorktreeRoot};
///
/// let holding_no_git = tempfile::tempdir().unwrap();
///
/// assert!(matches!(
///     WorktreeRoot::at(holding_no_git.path()),
///     Err(NoCheckoutRoot::HoldsNoGit { .. })
/// ));
/// ```
#[derive(Debug, thiserror::Error)]
pub enum NoCheckoutRoot {
    #[error("{} holds no {CHECKOUT_MARKER}, so it is no checkout's root", directory.display())]
    HoldsNoGit { directory: PathBuf },
    #[error("whether {} holds {CHECKOUT_MARKER} could not be read ({cause})", directory.display())]
    Unreadable {
        directory: PathBuf,
        #[source]
        cause: std::io::Error,
    },
}

const CHECKOUT_MARKER: &str = ".git";

impl WorktreeRoot {
    pub fn at(directory: &Path) -> Result<WorktreeRoot, NoCheckoutRoot> {
        match directory.join(CHECKOUT_MARKER).try_exists() {
            Ok(true) => Ok(WorktreeRoot(directory.to_path_buf())),
            Ok(false) => Err(NoCheckoutRoot::HoldsNoGit {
                directory: directory.to_path_buf(),
            }),
            Err(cause) => Err(NoCheckoutRoot::Unreadable {
                directory: directory.to_path_buf(),
                cause,
            }),
        }
    }

    pub fn discover(start: &Path) -> Discovered {
        let arguments = ["rev-parse", "--show-toplevel"];
        let answered = match git_in(start, &arguments) {
            Ok(answered) => answered,
            Err(could_not_ask) => return Discovered::Unanswered(could_not_ask.into()),
        };
        if !answered.succeeded() {
            return Discovered::OutsideTree;
        }
        let root = match answered.said() {
            Ok(said) => said.trim(),
            Err(not_text) => {
                return Discovered::Unanswered(Unanswered::not_text(&arguments)(not_text));
            }
        };
        if root.is_empty() {
            return Discovered::Unanswered(Unanswered::SaidNothing);
        }
        Discovered::InTree(WorktreeRoot(root.into()))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn head(&self) -> Result<Commit, Unanswered> {
        resolved(&self.0, &Revision::Head).map_err(|cause| Unanswered::Unresolved { cause })
    }

    pub fn git_path(&self, relative: &str) -> Option<PathBuf> {
        let Ok(answered) = git_in(&self.0, &["rev-parse", "--git-path", relative])
            .map_err(Unanswered::from)
            .and_then(|answered| answered.required().map_err(Unanswered::from))
        else {
            return None;
        };
        let Ok(said) = answered.said() else {
            return None;
        };
        let resolved = said.trim();
        if resolved.is_empty() {
            return None;
        }

        let resolved = Path::new(resolved);
        if resolved.is_absolute() {
            return Some(resolved.to_path_buf());
        }
        Some(self.0.join(resolved))
    }

    pub fn common_git_path(&self, relative: &str) -> Option<PathBuf> {
        let Ok(common) = git_common_directory(&self.0) else {
            return None;
        };
        Some(common.as_path().join(relative))
    }

    pub fn working_trees(&self) -> Result<NonZeroUsize, Unanswered> {
        let arguments = ["worktree", "list", "--porcelain"];
        let answered = git_in(&self.0, &arguments)?.required()?;
        let listed = answered
            .said()
            .map_err(Unanswered::not_text(&arguments))?
            .trim();
        NonZeroUsize::new(listed_in(listed).named.len()).ok_or(Unanswered::SaidNothing)
    }
}

impl From<&WorktreeRoot> for PathBuf {
    fn from(root: &WorktreeRoot) -> Self {
        root.0.clone()
    }
}

#[cfg(test)]
mod tests;
