use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{decoded, read_if_present, write_atomically};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HolderProcess {
    id: u32,
    started_at: u64,
}

impl HolderProcess {
    pub fn new(id: u32, started_at: u64) -> Self {
        Self { id, started_at }
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn started_at(&self) -> u64 {
        self.started_at
    }
}

/// Who takes a section lock: the worktree it works in, what it runs there, and its process where
/// the caller could read it. A section lock records it beside its file while held.
///
/// ```
/// use persisted_file::{Holder, HolderProcess};
///
/// let holder = Holder::new(
///     "C:/repositories/billing/.claude/worktrees/lane-12",
///     "pre-push gate",
///     Some(HolderProcess::new(4242, 133_000_000_000_000_000)),
/// );
///
/// assert_eq!(holder.running(), "pre-push gate");
/// assert_eq!(holder.process().map(|process| process.id()), Some(4242));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Holder {
    worktree: PathBuf,
    running: String,
    process: Option<HolderProcess>,
}

impl Holder {
    pub fn new(
        worktree: impl Into<PathBuf>,
        running: impl Into<String>,
        process: Option<HolderProcess>,
    ) -> Self {
        Self {
            worktree: worktree.into(),
            running: running.into(),
            process,
        }
    }

    pub fn worktree(&self) -> &Path {
        &self.worktree
    }

    pub fn running(&self) -> &str {
        &self.running
    }

    pub fn process(&self) -> Option<HolderProcess> {
        self.process
    }
}

const HOLDING_GENERATION: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CurrentGeneration;

impl Serialize for CurrentGeneration {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(HOLDING_GENERATION)
    }
}

impl<'de> Deserialize<'de> for CurrentGeneration {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match u64::deserialize(deserializer)? {
            HOLDING_GENERATION => Ok(Self),
            other => Err(serde::de::Error::custom(format!(
                "a holder record of generation {other}, where this reads generation \
                 {HOLDING_GENERATION}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Holding {
    generation: CurrentGeneration,
    holder: Holder,
    since: SystemTime,
}

impl Holding {
    pub fn new(holder: Holder, since: SystemTime) -> Self {
        Self {
            generation: CurrentGeneration,
            holder,
            since,
        }
    }

    pub fn holder(&self) -> &Holder {
        &self.holder
    }

    pub fn since(&self) -> SystemTime {
        self.since
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedHolder {
    Recorded(Holding),
    Unrecorded,
}

pub(crate) fn record_beside(lock: &Path) -> PathBuf {
    lock.with_added_extension("holder")
}

pub(crate) fn recorded_at(record: &Path) -> RecordedHolder {
    match read_if_present(record) {
        Ok(Some(text)) => recorded_in(&text),
        Ok(None) | Err(_) => RecordedHolder::Unrecorded,
    }
}

fn recorded_in(text: &str) -> RecordedHolder {
    match decoded::<Holding>(text) {
        Ok(holding) => RecordedHolder::Recorded(holding),
        Err(_) => RecordedHolder::Unrecorded,
    }
}

fn text_of(holding: &Holding) -> serde_json::Result<String> {
    serde_json::to_string_pretty(holding)
}

pub(crate) fn written_at(record: &Path, holding: &Holding) {
    written_through(record, holding, write_atomically, removed_at);
}

fn written_through(
    record: &Path,
    holding: &Holding,
    write: impl FnOnce(&Path, String) -> std::io::Result<()>,
    remove: impl FnOnce(&Path),
) {
    let written = text_of(holding)
        .map_err(std::io::Error::from)
        .and_then(|text| write(record, text));
    if written.is_err() {
        remove(record);
    }
}

pub(crate) fn removed_at(record: &Path) {
    let _ = std::fs::remove_file(record);
}

#[cfg(test)]
mod tests;
