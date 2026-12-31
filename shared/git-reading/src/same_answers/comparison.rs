use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroUsize;
use std::str::Utf8Error;

use git_names::Commit;
use strum::VariantArray;

use super::{Answers, path_named};
use crate::Unreadable;

const SHOWN_BYTES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, VariantArray)]
pub enum ReadKind {
    RevisionResolution,
    Blob,
    TreeListing,
    Reference,
    MergeBase,
    TreeDiff,
    TrackedCommit,
    Presence,
    Shallowness,
}

impl fmt::Display for ReadKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            ReadKind::RevisionResolution => "revision resolution",
            ReadKind::Blob => "blob",
            ReadKind::TreeListing => "recursive tree listing",
            ReadKind::Reference => "ref",
            ReadKind::MergeBase => "merge-base",
            ReadKind::TreeDiff => "tree diff",
            ReadKind::TrackedCommit => "tracked commit",
            ReadKind::Presence => "presence",
            ReadKind::Shallowness => "shallowness",
        })
    }
}

#[derive(Debug)]
pub enum Disagreement {
    Answered {
        git_reading: Option<Vec<u8>>,
        git: Option<Vec<u8>>,
    },
    TreeAbsent {
        of: Commit,
    },
    PathNotUtf8(Utf8Error),
    Unreadable(Unreadable),
}

impl From<Unreadable> for Disagreement {
    fn from(error: Unreadable) -> Self {
        Disagreement::Unreadable(error)
    }
}

impl fmt::Display for Disagreement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Disagreement::Answered { git_reading, git } => write!(
                formatter,
                "git-reading answered {}, git answered {}",
                Shown::from(git_reading.as_deref()),
                Shown::from(git.as_deref())
            ),
            Disagreement::TreeAbsent { of } => {
                write!(formatter, "git-reading found no tree for {of}")
            }
            Disagreement::PathNotUtf8(error) => {
                write!(formatter, "git-reading is asked only in UTF-8: {error}")
            }
            Disagreement::Unreadable(error) => write!(formatter, "git-reading refused: {error}"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Shown<'answer> {
    Nothing,
    Whole(&'answer [u8]),
    Cut { length: usize, start: &'answer [u8] },
}

impl<'answer> From<Option<&'answer [u8]>> for Shown<'answer> {
    fn from(answer: Option<&'answer [u8]>) -> Self {
        match answer {
            None => Shown::Nothing,
            Some(answer) if answer.len() <= SHOWN_BYTES => Shown::Whole(answer),
            Some(answer) => Shown::Cut {
                length: answer.len(),
                start: &answer[..SHOWN_BYTES],
            },
        }
    }
}

impl fmt::Display for Shown<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shown::Nothing => formatter.write_str("nothing"),
            Shown::Whole(answer) => write!(formatter, "\"{}\"", answer.escape_ascii()),
            Shown::Cut { length, start } => {
                write!(
                    formatter,
                    "{length} bytes starting \"{}\"",
                    start.escape_ascii()
                )
            }
        }
    }
}

#[derive(Debug)]
pub struct Difference {
    pub asked: String,
    pub disagreement: Disagreement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    NotRead,
    Agreed {
        reads: NonZeroUsize,
    },
    Differed {
        reads: NonZeroUsize,
        differences: NonZeroUsize,
    },
}

impl fmt::Display for Verdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Verdict::NotRead => formatter.write_str("not read"),
            Verdict::Agreed { reads } => write!(formatter, "agreed, {reads} reads"),
            Verdict::Differed { reads, differences } => {
                write!(formatter, "{differences} differences, {reads} reads")
            }
        }
    }
}

#[derive(Debug)]
struct Reads {
    made: NonZeroUsize,
    differences: Vec<Difference>,
}

impl Reads {
    fn one(differences: Vec<Difference>) -> Reads {
        Reads {
            made: NonZeroUsize::MIN,
            differences,
        }
    }

    fn absorb(&mut self, other: Reads) {
        self.made = self.made.saturating_add(other.made.get());
        self.differences.extend(other.differences);
    }

    fn verdict(&self) -> Verdict {
        match NonZeroUsize::new(self.differences.len()) {
            None => Verdict::Agreed { reads: self.made },
            Some(differences) => Verdict::Differed {
                reads: self.made,
                differences,
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct Comparison {
    commits: usize,
    reads: BTreeMap<ReadKind, Reads>,
}

impl Comparison {
    pub fn commits(&self) -> usize {
        self.commits
    }

    pub fn verdicts(&self) -> impl Iterator<Item = (ReadKind, Verdict)> {
        ReadKind::VARIANTS.iter().map(|kind| {
            let verdict = self
                .reads
                .get(kind)
                .map_or(Verdict::NotRead, Reads::verdict);
            (*kind, verdict)
        })
    }

    pub fn differences(&self) -> impl Iterator<Item = (ReadKind, &Difference)> {
        self.reads
            .iter()
            .flat_map(|(kind, reads)| reads.differences.iter().map(|found| (*kind, found)))
    }

    pub fn agreed(&self) -> bool {
        self.differences().next().is_none()
    }

    pub(super) fn count_commit(&mut self) {
        self.commits += 1;
    }

    pub(super) fn compare(
        &mut self,
        kind: ReadKind,
        asked: String,
        git_reading: Result<Option<Vec<u8>>, Disagreement>,
        git: Option<Vec<u8>>,
    ) {
        let disagreement = match git_reading {
            Ok(git_reading) if git_reading == git => None,
            Ok(git_reading) => Some(Disagreement::Answered { git_reading, git }),
            Err(disagreement) => Some(disagreement),
        };
        let differences = disagreement
            .into_iter()
            .map(|disagreement| Difference {
                asked: asked.clone(),
                disagreement,
            })
            .collect();
        self.record(kind, Reads::one(differences));
    }

    pub(super) fn compare_each(
        &mut self,
        kind: ReadKind,
        asked: &str,
        git_reading: Result<Answers, Disagreement>,
        git: &Answers,
    ) {
        let differences = match git_reading {
            Ok(git_reading) => differences_between(asked, &git_reading, git),
            Err(disagreement) => vec![Difference {
                asked: asked.to_owned(),
                disagreement,
            }],
        };
        self.record(kind, Reads::one(differences));
    }

    pub(super) fn absorb(&mut self, other: Comparison) {
        self.commits += other.commits;
        for (kind, reads) in other.reads {
            self.record(kind, reads);
        }
        for reads in self.reads.values_mut() {
            reads
                .differences
                .sort_by(|one, two| one.asked.cmp(&two.asked));
        }
    }

    fn record(&mut self, kind: ReadKind, reads: Reads) {
        match self.reads.entry(kind) {
            Entry::Vacant(unread) => {
                unread.insert(reads);
            }
            Entry::Occupied(read) => read.into_mut().absorb(reads),
        }
    }
}

fn differences_between(asked: &str, git_reading: &Answers, git: &Answers) -> Vec<Difference> {
    let paths: BTreeSet<&Vec<u8>> = git_reading.keys().chain(git.keys()).collect();
    paths
        .into_iter()
        .filter(|path| git_reading.get(*path) != git.get(*path))
        .map(|path| Difference {
            asked: format!("{asked}, {}", path_named(path)),
            disagreement: Disagreement::Answered {
                git_reading: git_reading.get(path).cloned(),
                git: git.get(path).cloned(),
            },
        })
        .collect()
}

impl fmt::Display for Comparison {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "commits read: {}", self.commits)?;
        for (kind, verdict) in self.verdicts() {
            writeln!(formatter, "{kind}: {verdict}")?;
        }
        for (
            kind,
            Difference {
                asked,
                disagreement,
            },
        ) in self.differences()
        {
            writeln!(formatter, "{kind} of {asked}: {disagreement}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
