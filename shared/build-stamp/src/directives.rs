use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use child_answer::{Answered, CouldNotAsk, NotText, git_environment::git_in};
use workspace_lock::{BuildClosure, PathClosureRefusal, RepositoryDirectory};

use crate::UNRECORDED;
use git_names::{Commit, NotACommit};

const MANIFEST: &str = "Cargo.toml";
const LOCK: &str = "Cargo.lock";

const PLACING: [&str; 3] = ["rev-parse", "--show-toplevel", "--show-prefix"];
const NEWEST_COMMIT: [&str; 3] = ["log", "-1", "--format=%H"];

#[derive(Debug)]
pub enum Unstampable {
    CouldNotAsk(CouldNotAsk),
    NotText {
        asked: &'static [&'static str],
        refusal: NotText,
    },
    NotACommit(NotACommit),
    Unplaced(String),
    ManifestUnreadable {
        path: PathBuf,
        cause: Option<std::io::Error>,
    },
    ClosureRefused(PathClosureRefusal),
}

impl fmt::Display for Unstampable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unstampable::CouldNotAsk(refusal) => write!(
                formatter,
                "{refusal}, so whether this build came from a repository is unknown and it \
                 cannot be stamped"
            ),
            Unstampable::NotText { asked, refusal } => write!(
                formatter,
                "git answered `{}` with {refusal}, so the build cannot be stamped",
                asked.join(" ")
            ),
            Unstampable::NotACommit(refusal) => write!(
                formatter,
                "git answered `{}` with a revision where {refusal}, so the build cannot be \
                 stamped",
                NEWEST_COMMIT.join(" ")
            ),
            Unstampable::Unplaced(said) => write!(
                formatter,
                "git answered `{}` with {said:?}, which names no top level, so the build \
                 cannot be stamped",
                PLACING.join(" ")
            ),
            Unstampable::ManifestUnreadable {
                path,
                cause: Some(cause),
            } => write!(
                formatter,
                "build-stamp could not read {}: {cause}, so the paths this build is stamped \
                 from cannot be listed and it cannot be stamped",
                path.display()
            ),
            Unstampable::ManifestUnreadable { path, cause: None } => write!(
                formatter,
                "build-stamp found no {}, so the paths this build is stamped from cannot be \
                 listed and it cannot be stamped",
                path.display()
            ),
            Unstampable::ClosureRefused(refusal) => write!(
                formatter,
                "build-stamp could not derive this crate's path-dependency closure: {refusal}, \
                 so the paths this build is stamped from cannot be listed and it cannot be \
                 stamped"
            ),
        }
    }
}

impl std::error::Error for Unstampable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Unstampable::CouldNotAsk(refusal) => Some(refusal),
            Unstampable::NotText { refusal, .. } => Some(refusal),
            Unstampable::NotACommit(refusal) => Some(refusal),
            Unstampable::Unplaced(_) => None,
            Unstampable::ManifestUnreadable { cause, .. } => cause
                .as_ref()
                .map(|cause| cause as &(dyn std::error::Error + 'static)),
            Unstampable::ClosureRefused(refusal) => Some(refusal),
        }
    }
}

impl From<CouldNotAsk> for Unstampable {
    fn from(refusal: CouldNotAsk) -> Self {
        Unstampable::CouldNotAsk(refusal)
    }
}

impl From<NotACommit> for Unstampable {
    fn from(refusal: NotACommit) -> Self {
        Unstampable::NotACommit(refusal)
    }
}

#[derive(Debug)]
pub struct Directives {
    pub stamp: String,
    pub watched: Vec<PathBuf>,
}

pub fn directives(manifest_directory: &Path) -> Result<Directives, Unstampable> {
    let Some(checkout) = Checkout::containing(manifest_directory)? else {
        return Ok(Directives {
            stamp: UNRECORDED.to_owned(),
            watched: Vec::new(),
        });
    };
    let stamped = checkout.stamped_paths()?;
    Ok(Directives {
        stamp: stamp_of(checkout.newest_commit_touching(&stamped)?),
        watched: stamped
            .iter()
            .map(|path| checkout.top_level.join(path))
            .collect(),
    })
}

struct Checkout {
    top_level: PathBuf,
    member: String,
}

impl Checkout {
    fn containing(directory: &Path) -> Result<Option<Self>, Unstampable> {
        let answered = git_in(directory, &PLACING)?;
        if !answered.succeeded() {
            return Ok(None);
        }
        let said = answered.said().map_err(|refusal| Unstampable::NotText {
            asked: &PLACING,
            refusal,
        })?;
        placed_by(said).map(Some)
    }

    fn stamped_paths(&self) -> Result<BTreeSet<String>, Unstampable> {
        let root_manifest = manifest_at(&self.top_level.join(MANIFEST))?;
        let unread = RefCell::new(None);
        let lookup = |directory: &RepositoryDirectory| match manifest_at(
            &self.top_level.join(directory.manifest()),
        ) {
            Ok(manifest) => Some(manifest),
            Err(refusal) => {
                unread.borrow_mut().get_or_insert(refusal);
                None
            }
        };
        let closure =
            BuildClosure::of(&root_manifest, &self.member, lookup).map_err(|refusal| {
                unread
                    .take()
                    .unwrap_or(Unstampable::ClosureRefused(refusal))
            })?;
        Ok(stamped_paths(&self.member, closure.directories()))
    }

    fn newest_commit_touching(
        &self,
        stamped: &BTreeSet<String>,
    ) -> Result<Option<Commit>, Unstampable> {
        let asked: Vec<&str> = NEWEST_COMMIT
            .into_iter()
            .chain(["--"])
            .chain(stamped.iter().map(String::as_str))
            .collect();
        let answered = git_in(&self.top_level, &asked)?;
        commit_in(&answered)
    }
}

fn manifest_at(path: &Path) -> Result<String, Unstampable> {
    let unreadable = |cause| Unstampable::ManifestUnreadable {
        path: path.to_path_buf(),
        cause,
    };
    persisted_file::read_if_present(path)
        .map_err(|cause| unreadable(Some(cause)))?
        .ok_or_else(|| unreadable(None))
}

fn placed_by(said: &str) -> Result<Checkout, Unstampable> {
    let mut lines = said.lines().map(str::trim);
    let Some(top_level) = lines.next().filter(|line| !line.is_empty()) else {
        return Err(Unstampable::Unplaced(said.to_owned()));
    };
    let member = lines.next().unwrap_or_default().trim_end_matches('/');
    Ok(Checkout {
        top_level: PathBuf::from(top_level),
        member: member.to_owned(),
    })
}

fn stamped_paths(member: &str, closure: &BTreeSet<RepositoryDirectory>) -> BTreeSet<String> {
    std::iter::once(member)
        .chain(closure.iter().map(RepositoryDirectory::as_str))
        .map(|directory| match directory {
            "" => ".".to_owned(),
            nested => nested.to_owned(),
        })
        .chain([LOCK.to_owned(), MANIFEST.to_owned()])
        .collect()
}

fn stamp_of(commit: Option<Commit>) -> String {
    commit.map_or_else(|| UNRECORDED.to_owned(), |commit| commit.to_string())
}

fn commit_in(answered: &Answered) -> Result<Option<Commit>, Unstampable> {
    let revision = answered
        .said()
        .map_err(|refusal| Unstampable::NotText {
            asked: &NEWEST_COMMIT,
            refusal,
        })?
        .trim();
    if revision.is_empty() {
        return Ok(None);
    }
    Ok(Some(Commit::try_from(revision)?))
}

#[cfg(test)]
mod tests;
