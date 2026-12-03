use std::path::PathBuf;

use crate::commit::Commit;
use crate::head::Head;
use crate::reference::{BranchName, RefName};

const WORKTREE_LINE: &str = "worktree";
const HEAD_LINE: &str = "HEAD";
const BRANCH_LINE: &str = "branch";
const DETACHED_LINE: &str = "detached";
const BARE_LINE: &str = "bare";
const LOCKED_LINE: &str = "locked";
const PRUNABLE_LINE: &str = "prunable";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisteredHead {
    On(Head),
    DetachedAtNoCommitGitWouldName { spelled: String },
    Bare,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Registered,
    Locked { reason: Option<String> },
    Prunable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub checkout: PathBuf,
    pub head: RegisteredHead,
    pub state: State,
}

impl Registration {
    /// The branch the checkout is on, where it is on one.
    ///
    /// ```
    /// use git_names::BranchName;
    /// use git_names::worktree_list::listed_in;
    ///
    /// let listing = listed_in(concat!(
    ///     "worktree /repositories/billing\n",
    ///     "HEAD 1111111111111111111111111111111111111111\n",
    ///     "branch refs/heads/main\n",
    /// ));
    /// let main = listing.main.expect("the repository's own checkout");
    ///
    /// assert_eq!(
    ///     main.branch(),
    ///     Some(&BranchName::try_from("main").expect("a branch name"))
    /// );
    /// ```
    pub fn branch(&self) -> Option<&BranchName> {
        match &self.head {
            RegisteredHead::On(Head::Branch(on)) => Some(on),
            RegisteredHead::On(Head::Detached(_) | Head::OtherRef(_))
            | RegisteredHead::DetachedAtNoCommitGitWouldName { .. }
            | RegisteredHead::Bare => None,
        }
    }

    pub fn is_prunable(&self) -> bool {
        match self.state {
            State::Prunable { .. } => true,
            State::Registered | State::Locked { .. } => false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub main: Option<Registration>,
    pub linked: Vec<Registration>,
    pub named: Vec<PathBuf>,
}

impl Listing {
    pub fn registrations(&self) -> impl Iterator<Item = &Registration> {
        self.main.iter().chain(&self.linked)
    }
}

/// Reads what `git worktree list --porcelain` printed: the repository's own checkout apart from
/// the worktrees it holds, and every checkout git named, whether or not its stanza could be read.
///
/// ```
/// use git_names::worktree_list::{RegisteredHead, listed_in};
/// use git_names::{BranchName, Head};
///
/// let listing = listed_in(concat!(
///     "worktree /repositories/billing\n",
///     "HEAD 1111111111111111111111111111111111111111\n",
///     "branch refs/heads/main\n",
/// ));
///
/// assert_eq!(
///     listing.main.expect("the repository's own checkout").head,
///     RegisteredHead::On(Head::Branch(BranchName::try_from("main").expect("a branch name")))
/// );
/// ```
pub fn listed_in(porcelain: &str) -> Listing {
    let mut named = Vec::new();
    let mut listed = Vec::new();
    let mut building: Option<Building> = None;

    for line in porcelain.lines() {
        let line = line.trim_end();
        let (key, value) = match line.split_once(' ') {
            Some((key, value)) => (key, Some(value)),
            None => (line, None),
        };

        match key {
            WORKTREE_LINE => {
                if let Some(finished) = building.take() {
                    listed.extend(finished.settled());
                }
                if let Some(path) = value {
                    let checkout = PathBuf::from(path);
                    named.push(checkout.clone());
                    building = Some(Building::at(checkout));
                }
            }
            HEAD_LINE => {
                if let (Some(building), Some(commit)) = (building.as_mut(), value) {
                    building.detached_head = Some(match Commit::try_from(commit) {
                        Ok(commit) => RegisteredHead::On(Head::Detached(commit)),
                        Err(_) => RegisteredHead::DetachedAtNoCommitGitWouldName {
                            spelled: commit.to_owned(),
                        },
                    });
                }
            }
            BRANCH_LINE => {
                if let (Some(building), Some(reference)) = (building.as_mut(), value) {
                    building.head = match RefName::try_from(reference) {
                        Ok(reference) => Some(RegisteredHead::On(Head::from(reference))),
                        Err(_) => None,
                    };
                }
            }
            DETACHED_LINE => {
                if let Some(building) = building.as_mut() {
                    building.head = building.detached_head.clone();
                }
            }
            BARE_LINE => {
                if let Some(building) = building.as_mut() {
                    building.head = Some(RegisteredHead::Bare);
                }
            }
            LOCKED_LINE => {
                if let Some(building) = building.as_mut() {
                    building.locked = Some(value.map(str::to_owned));
                }
            }
            PRUNABLE_LINE => {
                if let Some(building) = building.as_mut() {
                    building.prunable = Some(value.unwrap_or_default().to_owned());
                }
            }
            _ => {}
        }
    }

    if let Some(finished) = building.take() {
        listed.extend(finished.settled());
    }

    let mut listed = listed.into_iter();
    Listing {
        main: listed.next(),
        linked: listed.collect(),
        named,
    }
}

struct Building {
    checkout: PathBuf,
    detached_head: Option<RegisteredHead>,
    head: Option<RegisteredHead>,
    locked: Option<Option<String>>,
    prunable: Option<String>,
}

impl Building {
    fn at(checkout: PathBuf) -> Self {
        Self {
            checkout,
            detached_head: None,
            head: None,
            locked: None,
            prunable: None,
        }
    }

    fn settled(self) -> Option<Registration> {
        let head = self.head?;
        let state = match (self.locked, self.prunable) {
            (Some(reason), _) => State::Locked { reason },
            (None, Some(reason)) => State::Prunable { reason },
            (None, None) => State::Registered,
        };
        Some(Registration {
            checkout: self.checkout,
            head,
            state,
        })
    }
}

#[cfg(test)]
mod tests;
