use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use git_names::Commit;

use super::Answers;
use crate::Unreadable;

const SHOWN_BYTES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReadKind {
    RevisionResolution,
    Blob,
    TreeListing,
    Reference,
    MergeBase,
    TreeDiff,
}

impl ReadKind {
    pub const ALL: [ReadKind; 6] = [
        ReadKind::RevisionResolution,
        ReadKind::Blob,
        ReadKind::TreeListing,
        ReadKind::Reference,
        ReadKind::MergeBase,
        ReadKind::TreeDiff,
    ];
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
                shown(git_reading.as_deref()),
                shown(git.as_deref())
            ),
            Disagreement::TreeAbsent { of } => {
                write!(formatter, "git-reading found no tree for {of}")
            }
            Disagreement::Unreadable(error) => write!(formatter, "git-reading refused: {error}"),
        }
    }
}

fn shown(answer: Option<&[u8]>) -> String {
    match answer {
        None => "nothing".to_owned(),
        Some(answer) if answer.len() <= SHOWN_BYTES => format!("\"{}\"", answer.escape_ascii()),
        Some(answer) => format!(
            "{} bytes starting \"{}\"",
            answer.len(),
            answer[..SHOWN_BYTES].escape_ascii()
        ),
    }
}

#[derive(Debug)]
pub struct Difference {
    pub kind: ReadKind,
    pub asked: String,
    pub disagreement: Disagreement,
}

impl fmt::Display for Difference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} of {}: {}",
            self.kind, self.asked, self.disagreement
        )
    }
}

#[derive(Debug, Default)]
pub struct Comparison {
    pub commits: usize,
    pub reads: BTreeMap<ReadKind, usize>,
    pub differences: Vec<Difference>,
}

impl Comparison {
    pub fn agreed(&self) -> bool {
        self.differences.is_empty()
    }

    pub(super) fn compare(
        &mut self,
        kind: ReadKind,
        asked: String,
        git_reading: Result<Option<Vec<u8>>, Disagreement>,
        git: Option<Vec<u8>>,
    ) {
        self.counted(kind);
        match git_reading {
            Ok(git_reading) if git_reading == git => {}
            Ok(git_reading) => {
                self.differs(kind, asked, Disagreement::Answered { git_reading, git });
            }
            Err(disagreement) => self.differs(kind, asked, disagreement),
        }
    }

    pub(super) fn compare_each(
        &mut self,
        kind: ReadKind,
        asked: &str,
        git_reading: Result<Answers, Disagreement>,
        git: &Answers,
    ) {
        self.counted(kind);
        let git_reading = match git_reading {
            Ok(git_reading) => git_reading,
            Err(disagreement) => return self.differs(kind, asked.to_owned(), disagreement),
        };
        let paths: BTreeSet<&String> = git_reading.keys().chain(git.keys()).collect();
        for path in paths {
            let (git_reading, git) = (git_reading.get(path).cloned(), git.get(path).cloned());
            if git_reading != git {
                let disagreement = Disagreement::Answered { git_reading, git };
                self.differs(kind, format!("{asked}, {path}"), disagreement);
            }
        }
    }

    pub(super) fn absorb(&mut self, other: Comparison) {
        self.commits += other.commits;
        for (kind, reads) in other.reads {
            *self.reads.entry(kind).or_default() += reads;
        }
        self.differences.extend(other.differences);
        self.differences
            .sort_by(|one, two| (one.kind, &one.asked).cmp(&(two.kind, &two.asked)));
    }

    fn counted(&mut self, kind: ReadKind) {
        *self.reads.entry(kind).or_default() += 1;
    }

    fn differs(&mut self, kind: ReadKind, asked: String, disagreement: Disagreement) {
        self.differences.push(Difference {
            kind,
            asked,
            disagreement,
        });
    }
}

impl fmt::Display for Comparison {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "commits read: {}", self.commits)?;
        for kind in ReadKind::ALL {
            let reads = self.reads.get(&kind).copied().unwrap_or_default();
            let differences = self
                .differences
                .iter()
                .filter(|difference| difference.kind == kind)
                .count();
            let verdict = match (reads, differences) {
                (0, _) => "not read".to_owned(),
                (_, 0) => "agreed".to_owned(),
                (_, differences) => format!("{differences} differences"),
            };
            writeln!(formatter, "{kind}: {verdict}, {reads} reads")?;
        }
        for difference in &self.differences {
            writeln!(formatter, "{difference}")?;
        }
        Ok(())
    }
}
