#[cfg(test)]
mod tests;

use {
    crate::{
        configuration::{CloneDepth, GitCommit, GitReferenceName},
        machine::clone_reading::CloneHold,
    },
    std::path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalHistory {
    Whole,
    Shallow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneStanding {
    pub has_unfinished_work: bool,
    pub commit_on_no_reference: Option<GitCommit>,
    pub is_checked_out_in_another_worktree: bool,
    pub history: LocalHistory,
    pub has_the_branch: bool,
}

impl CloneStanding {
    pub fn depth_to_fetch(
        self,
        clone_directory: &Path,
        branch: &GitReferenceName,
        declared: Option<CloneDepth>,
    ) -> Result<Option<CloneDepth>, CloneHold> {
        if self.has_unfinished_work {
            return Err(CloneHold::UnfinishedWork(clone_directory.to_path_buf()));
        }
        if let Some(commit) = self.commit_on_no_reference {
            return Err(CloneHold::CommitsOnNoBranch(commit));
        }
        if self.is_checked_out_in_another_worktree {
            return Err(CloneHold::CheckedOutInAnotherWorktree(branch.clone()));
        }

        Ok(match (self.history, self.has_the_branch) {
            (LocalHistory::Shallow, false) => declared,
            (LocalHistory::Shallow, true) | (LocalHistory::Whole, _) => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnBranch {
    Absent,
    HoldsTheTip(GitCommit),
    BehindWithItsCommitsHeldElsewhere,
    HoldsCommitsNothingElseHolds(GitCommit),
}

impl OwnBranch {
    pub fn destination(
        self,
        branch: &GitReferenceName,
        tip: GitCommit,
    ) -> Result<GitCommit, CloneHold> {
        match self {
            OwnBranch::Absent | OwnBranch::BehindWithItsCommitsHeldElsewhere => Ok(tip),
            OwnBranch::HoldsTheTip(own) => Ok(own),
            OwnBranch::HoldsCommitsNothingElseHolds(commit) => {
                Err(CloneHold::CommitsOnlyInTheClone {
                    branch: branch.clone(),
                    commit,
                })
            }
        }
    }
}
