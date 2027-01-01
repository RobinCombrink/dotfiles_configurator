use {
    cargo_workspace::{Fingerprint, LoadRefusal, LockRefusal, MetadataUnreadable},
    configuration::{BinaryName, PackageName},
    git_names::Commit,
    git_reading::{OffBranch, Presence, Unreadable, Why},
    machine_manifest_document::{Host, MemberHosts},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
        sync::Arc,
    },
};

#[cfg(test)]
pub(crate) mod tests;

#[derive(Debug, Clone, PartialEq)]
pub struct MemberReading {
    pub directory: PathBuf,
    pub desired: Fingerprint,
    pub binaries: BTreeSet<BinaryName>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceReading {
    pub revision: Commit,
    pub members: BTreeMap<PackageName, MemberReading>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackedMember {
    pub hosts: MemberHosts,
    pub reading: MemberReading,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackedWorkspace {
    pub revision: Commit,
    pub members: BTreeMap<PackageName, TrackedMember>,
}

impl TrackedWorkspace {
    // ADR 0051
    pub fn on(self, host: Host) -> WorkspaceReading {
        WorkspaceReading {
            revision: self.revision,
            members: self
                .members
                .into_iter()
                .filter(|(_, member)| member.hosts.includes(host))
                .map(|(crate_name, member)| (crate_name, member.reading))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum WorkspaceReadFailure {
    #[error("{}", unread(.error))]
    CloneUnreadable {
        clone: PathBuf,
        #[source]
        error: Unreadable,
    },
    #[error("{}", untracked(.why))]
    Untracked { clone: PathBuf, why: Why },
    #[error("{}", not_read(.commit, .presence))]
    NotACommitHere { commit: Commit, presence: Presence },
    #[error("{0}")]
    LoadRefused(#[source] Arc<LoadRefusal>),
    #[error("{0}")]
    MetadataRefused(#[source] Arc<MetadataUnreadable>),
    #[error("{0}")]
    LockRefused(#[source] Arc<LockRefusal>),
    #[error("it holds no Cargo.lock at {commit}")]
    NoLock { commit: Commit },
}

fn not_read(commit: &Commit, presence: &Presence) -> String {
    match presence {
        Presence::Absent => format!("{commit} is not in this clone"),
        Presence::NotACommit { kind } => {
            format!("{commit} names a {kind} in this clone rather than a commit")
        }
        Presence::Present => format!("{commit} is in this clone and was not read"),
    }
}

fn unread(error: &Unreadable) -> String {
    match error {
        Unreadable::Repository { fault, .. } => {
            format!("its repository could not be read: {fault}")
        }
        within => within.to_string(),
    }
}

fn untracked(why: &Why) -> String {
    match why {
        Why::NotABranch {
            head: OffBranch::Detached(commit),
        } => format!("it has no branch checked out: its HEAD is at {commit}"),
        Why::NotABranch {
            head: OffBranch::OtherRef(reference),
        } => format!("it has no branch checked out: its HEAD is on {reference}"),
        Why::NoUpstream { branch } => format!("its branch {branch} tracks no remote branch"),
        Why::Unborn { branch } => format!("its branch {branch} has no commit yet"),
        Why::UpstreamAbsent { upstream } => {
            format!("it holds no {upstream}, which its checked-out branch tracks")
        }
        Why::UpstreamNotACommit { upstream, kind } => format!(
            "its checked-out branch tracks {upstream}, which names a {kind} rather than a commit"
        ),
    }
}
