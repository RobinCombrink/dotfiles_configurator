use {
    crate::{
        configuration::{GitCommit, GitReferenceName},
        configuration_source::EnvironmentFailure,
    },
    std::{error::Error, fmt::Display, path::PathBuf, sync::Arc},
};

#[derive(Debug, Clone)]
pub enum CloneReadFailure {
    Unopened {
        clone: PathBuf,
        error: Arc<git2::Error>,
    },
    HeadUnread {
        clone: PathBuf,
        error: Arc<git2::Error>,
    },
    AccountUnavailable(Arc<EnvironmentFailure>),
    OriginUnlisted {
        clone: PathBuf,
        error: Arc<git2::Error>,
    },
    OriginHoldsNoBranch {
        clone: PathBuf,
        branch: GitReferenceName,
    },
}

impl Display for CloneReadFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloneReadFailure::Unopened { clone, error } => write!(
                formatter,
                "Could not open the clone at {}: {error}",
                clone.display()
            ),
            CloneReadFailure::HeadUnread { clone, error } => write!(
                formatter,
                "Could not read what the clone at {} has checked out: {error}",
                clone.display()
            ),
            CloneReadFailure::AccountUnavailable(failure) => Display::fmt(failure, formatter),
            CloneReadFailure::OriginUnlisted { clone, error } => write!(
                formatter,
                "The origin of the clone at {} could not list its branches: {error}",
                clone.display()
            ),
            CloneReadFailure::OriginHoldsNoBranch { clone, branch } => write!(
                formatter,
                "The origin of the clone at {} holds no branch named {branch}",
                clone.display()
            ),
        }
    }
}

impl Error for CloneReadFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            CloneReadFailure::Unopened { error, .. }
            | CloneReadFailure::HeadUnread { error, .. }
            | CloneReadFailure::OriginUnlisted { error, .. } => Some(error.as_ref()),
            CloneReadFailure::AccountUnavailable(failure) => Some(failure.as_ref()),
            CloneReadFailure::OriginHoldsNoBranch { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckedOut {
    Branch(GitReferenceName),
    NoBranch,
}

impl Display for CheckedOut {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckedOut::Branch(name) => Display::fmt(name, formatter),
            CheckedOut::NoBranch => formatter.write_str("no branch"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginTip {
    Held,
    Missing(GitCommit),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadReading {
    pub checked_out: CheckedOut,
    pub commit: GitCommit,
    pub tip: OriginTip,
}

impl HeadReading {
    /// ```
    /// # use dotfiles_configurator::{
    /// #     configuration::{GitCommit, GitReferenceName},
    /// #     machine::clone_reading::{CheckedOut, HeadReading, OriginTip},
    /// # };
    /// let stable = GitReferenceName::from("stable");
    /// let reading = HeadReading {
    ///     checked_out: CheckedOut::Branch(stable.clone()),
    ///     commit: GitCommit::try_from("3bd27908c1a2b3c4d5e6f708192a3b4c5d6e7f80").unwrap(),
    ///     tip: OriginTip::Held,
    /// };
    ///
    /// assert_eq!(reading.clone().drift_from(&stable), None);
    /// assert!(reading.drift_from(&GitReferenceName::from("beta")).is_some());
    /// ```
    pub fn drift_from(self, declared: &GitReferenceName) -> Option<BranchDrift> {
        if self.checked_out != CheckedOut::Branch(declared.clone()) {
            return Some(BranchDrift::NotCheckedOut {
                declared: declared.clone(),
                checked_out: self.checked_out,
            });
        }

        match self.tip {
            OriginTip::Held => None,
            OriginTip::Missing(tip) => Some(BranchDrift::WithoutTheTip {
                branch: declared.clone(),
                commit: self.commit,
                tip,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchDrift {
    NotCheckedOut {
        declared: GitReferenceName,
        checked_out: CheckedOut,
    },
    WithoutTheTip {
        branch: GitReferenceName,
        commit: GitCommit,
        tip: GitCommit,
    },
}

impl Display for BranchDrift {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BranchDrift::NotCheckedOut {
                declared,
                checked_out,
            } => write!(
                formatter,
                "it has {checked_out} checked out, and the branch declared is {declared}"
            ),
            BranchDrift::WithoutTheTip {
                branch,
                commit,
                tip,
            } => write!(
                formatter,
                "its {branch} is at {commit}, and origin's is at {tip}"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneHold {
    UnfinishedWork(PathBuf),
    FilesInTheWay(PathBuf),
    NoFastForward {
        branch: GitReferenceName,
        commit: GitCommit,
        tip: GitCommit,
    },
    CommitsOnNoBranch(GitCommit),
    CheckedOutInAnotherWorktree(GitReferenceName),
}

impl Display for CloneHold {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloneHold::UnfinishedWork(clone) => write!(
                formatter,
                "{} holds uncommitted changes, or a merge or rebase nobody has finished",
                clone.display()
            ),
            CloneHold::FilesInTheWay(clone) => write!(
                formatter,
                "{} holds files git does not track where the branch has files of its own",
                clone.display()
            ),
            CloneHold::NoFastForward {
                branch,
                commit,
                tip,
            } => write!(
                formatter,
                "its {branch} is at {commit}, which origin's {branch} at {tip} does not descend \
                 from, so it cannot be fast-forwarded"
            ),
            CloneHold::CommitsOnNoBranch(commit) => write!(
                formatter,
                "it has {commit} checked out, which no branch or tag holds"
            ),
            CloneHold::CheckedOutInAnotherWorktree(branch) => {
                write!(formatter, "another worktree of it has {branch} checked out")
            }
        }
    }
}
