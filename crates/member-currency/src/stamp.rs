use std::fmt;

use cargo_names::BinaryName;
use git_names::{Commit, UNRECORDED};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stamp<F> {
    Commit(Commit),
    Unrecorded,
    Unreadable(UnreadableStamp<F>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnreadableStamp<F> {
    NamesNoCommit { printed: String },
    RunFailed(F),
}

impl<F: fmt::Display> fmt::Display for UnreadableStamp<F> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnreadableStamp::NamesNoCommit { printed } => write!(
                formatter,
                "it reports \"{printed}\" rather than its name and the commit it was built from"
            ),
            UnreadableStamp::RunFailed(failure) => failure.fmt(formatter),
        }
    }
}

// 2026-10-05: `stop-gate --version` and `sweep --version` print `<name> <commit>` with the whole
// forty-character commit and exit 0, and a binary built without the stamp prints its package
// version instead, as `committed --version` printing `committed 1.1.11` does. Windows 11.
impl<F> Stamp<F> {
    pub fn reported_by(binary: &BinaryName, asked: Result<impl AsRef<str>, F>) -> Self {
        let output = match asked {
            Ok(output) => output,
            Err(failure) => return Stamp::Unreadable(UnreadableStamp::RunFailed(failure)),
        };
        let printed = output.as_ref().trim();
        let build = printed
            .split_once(' ')
            .filter(|(name, _)| *name == binary.as_ref())
            .map(|(_, build)| build);
        if build == Some(UNRECORDED) {
            return Stamp::Unrecorded;
        }

        match build.map(Commit::try_from) {
            Some(Ok(commit)) => Stamp::Commit(commit),
            Some(Err(_)) | None => Stamp::Unreadable(UnreadableStamp::NamesNoCommit {
                printed: printed.to_owned(),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
