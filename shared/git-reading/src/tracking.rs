use git_names::{BranchName, Commit, Head, RefName};
use gix::refs::{FullNameRef, TargetRef};
use gix::remote::Direction;

use crate::entry::commit_named;
use crate::repository::Peeled;
use crate::unreadable::{HeadFault, StoreError, Unreadable, UpstreamFault};
use crate::{ObjectKind, Repository};

const HEAD: &str = "HEAD";
const THIS_REPOSITORY: &str = ".";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tracking {
    Tracked {
        branch: BranchName,
        upstream: RefName,
        commit: Commit,
    },
    Untracked(Why),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    NotABranch { head: OffBranch },
    Unborn { branch: BranchName },
    NoUpstream { branch: BranchName },
    UpstreamAbsent { upstream: RefName },
    UpstreamNotACommit { upstream: RefName, kind: ObjectKind },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OffBranch {
    Detached(Commit),
    OtherRef(RefName),
}

impl Repository {
    pub fn tracked_commit(&self) -> Result<Tracking, Unreadable> {
        let not_a_branch = |head| Ok(Tracking::Untracked(Why::NotABranch { head }));
        let branch = match self.head()? {
            Head::Branch(branch) => branch,
            Head::Detached(commit) => return not_a_branch(OffBranch::Detached(commit)),
            Head::OtherRef(reference) => return not_a_branch(OffBranch::OtherRef(reference)),
        };
        if self.reference(&branch.local_reference())?.is_none() {
            return Ok(Tracking::Untracked(Why::Unborn { branch }));
        }
        let upstream = self
            .upstream_of(&branch)
            .map_err(|fault| Unreadable::Upstream {
                of: branch.clone(),
                fault,
            })?;
        let Some(upstream) = upstream else {
            return Ok(Tracking::Untracked(Why::NoUpstream { branch }));
        };
        let named = self
            .named_by(upstream.as_str())
            .map_err(|error| Unreadable::Reference {
                reference: upstream.clone(),
                fault: self.met(error),
            })?;
        Ok(match named {
            None => Tracking::Untracked(Why::UpstreamAbsent { upstream }),
            Some(Peeled::Other(kind)) => {
                Tracking::Untracked(Why::UpstreamNotACommit { upstream, kind })
            }
            Some(Peeled::Commit(commit)) => Tracking::Tracked {
                branch,
                upstream,
                commit: commit_named(commit.id),
            },
        })
    }

    fn head(&self) -> Result<Head, Unreadable> {
        self.head_read().map_err(|fault| Unreadable::Head { fault })
    }

    fn head_read(&self) -> Result<Head, HeadFault> {
        let found = self
            .opened
            .try_find_reference(HEAD)
            .map_err(|error| HeadFault::Store(StoreError::of(error)))?
            .ok_or(HeadFault::Absent)?;
        match found.target() {
            TargetRef::Object(commit) => Ok(Head::Detached(commit_named(commit.to_owned()))),
            TargetRef::Symbolic(reference) => {
                let spelled =
                    String::from_utf8(reference.as_bstr().to_vec()).map_err(HeadFault::NotUtf8)?;
                let reference = RefName::try_from(spelled).map_err(HeadFault::NotARef)?;
                Ok(Head::from(reference))
            }
        }
    }

    fn upstream_of(&self, branch: &BranchName) -> Result<Option<RefName>, UpstreamFault> {
        let follows_a_local_branch = self
            .opened
            .branch_remote_name(branch.as_str(), Direction::Fetch)
            .is_some_and(|remote| remote.as_bstr() == THIS_REPOSITORY);
        if follows_a_local_branch {
            return Ok(None);
        }
        let local = branch.local_reference();
        let Ok(local) = <&FullNameRef>::try_from(local.as_str()) else {
            return Ok(None);
        };
        let Some(upstream) = self
            .opened
            .branch_remote_tracking_ref_name(local, Direction::Fetch)
            .transpose()
            .map_err(|error| UpstreamFault::Configuration(StoreError::of(error)))?
        else {
            return Ok(None);
        };
        let spelled =
            String::from_utf8(upstream.as_bstr().to_vec()).map_err(UpstreamFault::NotUtf8)?;
        RefName::try_from(spelled)
            .map(Some)
            .map_err(UpstreamFault::NotARef)
    }
}

#[cfg(test)]
mod tests;
