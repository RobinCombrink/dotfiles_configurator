use std::fmt;

use cargo_workspace::{Fingerprint, FingerprintDifference};
use git_names::Commit;

use crate::{Stamp, UnreadableStamp};

// ADR 0040
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnCopy<F, E> {
    Current,
    Drifted(CopyDrift<F, E>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyDrift<F, E> {
    Absent,
    Stale(Staleness<F, E>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Staleness<F, E> {
    ContentDiffers(FingerprintDifference),
    NoSuchMemberAt(Commit),
    UnreadableCommit { commit: Commit, failure: E },
    Unrecorded,
    Unreadable(UnreadableStamp<F>),
}

impl<F: fmt::Display, E: fmt::Display> fmt::Display for CopyDrift<F, E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CopyDrift::Absent => formatter.write_str("absent"),
            CopyDrift::Stale(staleness) => write!(formatter, "stale: {staleness}"),
        }
    }
}

impl<F: fmt::Display, E: fmt::Display> fmt::Display for Staleness<F, E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Staleness::ContentDiffers(difference) => difference.fmt(formatter),
            Staleness::NoSuchMemberAt(commit) => write!(
                formatter,
                "it reports {commit}, where the workspace held no such member"
            ),
            Staleness::UnreadableCommit { commit, failure } => write!(
                formatter,
                "it reports {commit}, which this clone cannot answer for: {failure}"
            ),
            Staleness::Unrecorded => {
                formatter.write_str("it reports a build that recorded no commit")
            }
            Staleness::Unreadable(stamp) => stamp.fmt(formatter),
        }
    }
}

pub fn currency_of<'built, F, E>(
    stamp: Option<Stamp<F>>,
    tracked: &Commit,
    desired: &Fingerprint,
    built_at: impl FnOnce(&Commit) -> Result<Option<&'built Fingerprint>, E>,
) -> OwnCopy<F, E> {
    let commit = match stamp {
        None => return OwnCopy::Drifted(CopyDrift::Absent),
        Some(Stamp::Unrecorded) => return stale(Staleness::Unrecorded),
        Some(Stamp::Unreadable(stamp)) => return stale(Staleness::Unreadable(stamp)),
        Some(Stamp::Commit(commit)) => commit,
    };
    if commit == *tracked {
        return OwnCopy::Current;
    }

    match built_at(&commit) {
        Err(failure) => stale(Staleness::UnreadableCommit { commit, failure }),
        Ok(None) => stale(Staleness::NoSuchMemberAt(commit)),
        Ok(Some(built)) => match desired.difference_from(built) {
            None => OwnCopy::Current,
            Some(difference) => stale(Staleness::ContentDiffers(difference)),
        },
    }
}

fn stale<F, E>(staleness: Staleness<F, E>) -> OwnCopy<F, E> {
    OwnCopy::Drifted(CopyDrift::Stale(staleness))
}

#[cfg(test)]
mod tests;
