use std::path::{Path, PathBuf};

use git_names::worktree_list::{RegisteredHead, listed_in};

use crate::common_directory::Unlocated;
use crate::git_environment::git_in;
use crate::{Answered, NotText};

const LISTING_WORKTREES: [&str; 3] = ["worktree", "list", "--porcelain"];

/// The checkout git lists first among a repository's worktrees, whichever of its checkouts asks,
/// spelled as `dunce::canonicalize` gives it. [`MainCheckout::of`] is its only constructor.
///
/// ```compile_fail
/// let forged = child_answer::main_checkout::MainCheckout {
///     path: std::path::PathBuf::new(),
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainCheckout {
    path: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum NoMainCheckout {
    #[error(transparent)]
    Unlocated(Unlocated),
    #[error(
        "{} is a bare repository, which has no main checkout to keep worktrees under",
        .repository.display()
    )]
    Bare { repository: PathBuf },
    #[error("`git worktree list --porcelain` in {} named no main checkout", .asked.display())]
    Unlisted { asked: PathBuf },
    #[error(
        "the main checkout {} that git lists could not be read ({cause})",
        .checkout.display()
    )]
    Unreadable {
        checkout: PathBuf,
        #[source]
        cause: std::io::Error,
    },
}

impl MainCheckout {
    pub fn of(checkout: &Path) -> Result<MainCheckout, NoMainCheckout> {
        let answered = git_in(checkout, &LISTING_WORKTREES).map_err(|could_not_ask| {
            NoMainCheckout::Unlocated(Unlocated::CouldNotAsk(could_not_ask))
        })?;
        let listed = listed_by(checkout, answered)?;
        let path = dunce::canonicalize(&listed).map_err(|cause| NoMainCheckout::Unreadable {
            checkout: listed,
            cause,
        })?;
        Ok(MainCheckout { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn worktrees(&self) -> PathBuf {
        self.path.join(claude_home::worktrees_within_a_checkout())
    }
}

fn listed_by(asked: &Path, answered: Answered) -> Result<PathBuf, NoMainCheckout> {
    let answered = answered
        .required()
        .map_err(|refused| NoMainCheckout::Unlocated(Unlocated::Refused(refused)))?;
    let said = answered
        .said()
        .map_err(|not_text: NotText| NoMainCheckout::Unlocated(Unlocated::NotText(not_text)))?;
    let listing = listed_in(said);
    let unlisted = || NoMainCheckout::Unlisted {
        asked: asked.to_path_buf(),
    };
    let first = listing.named.first().ok_or_else(unlisted)?;
    let main = listing
        .main
        .filter(|main| &main.checkout == first)
        .ok_or_else(unlisted)?;
    match main.head {
        RegisteredHead::Bare => Err(NoMainCheckout::Bare {
            repository: main.checkout,
        }),
        RegisteredHead::On(_) | RegisteredHead::DetachedAtNoCommitGitWouldName { .. } => {
            Ok(main.checkout)
        }
    }
}

#[cfg(test)]
mod tests;
