use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use cargo_workspace::{Build, LoadRefusal, MemberDirectory, Reached, WorkingTree, Workspace};
use child_answer::{Answered, CouldNotAsk, NotText, git_environment::git_in};

use crate::UNRECORDED;
use git_names::{Commit, NotACommit};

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
    Unloaded(LoadRefusal),
    NotAMember {
        directory: PathBuf,
        root: PathBuf,
    },
    RootedAboveTheCheckout {
        prefix: String,
        member: MemberDirectory,
    },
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
            Unstampable::Unloaded(refusal) => write!(
                formatter,
                "build-stamp could not load this crate's workspace: {refusal}, so the paths \
                 this build is stamped from cannot be listed and it cannot be stamped"
            ),
            Unstampable::NotAMember { directory, root } => write!(
                formatter,
                "{} is not a member of the workspace rooted at {}, so the paths this build is \
                 stamped from cannot be listed and it cannot be stamped",
                directory.display(),
                root.display()
            ),
            Unstampable::RootedAboveTheCheckout { prefix, member } => write!(
                formatter,
                "git places this crate at {prefix:?} beneath its top level, which does not end \
                 in {member}, where its workspace places it, so its workspace is rooted above the \
                 checkout and the build cannot be stamped"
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
            Unstampable::Unplaced(_)
            | Unstampable::NotAMember { .. }
            | Unstampable::RootedAboveTheCheckout { .. } => None,
            Unstampable::Unloaded(refusal) => Some(refusal),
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
    let stamped = checkout.stamped_paths(manifest_directory)?;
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

    fn stamped_paths(&self, manifest_directory: &Path) -> Result<BTreeSet<String>, Unstampable> {
        let source = WorkingTree::containing(manifest_directory).map_err(Unstampable::Unloaded)?;
        let root = source.root().to_path_buf();
        let workspace = Workspace::load(source).map_err(Unstampable::Unloaded)?;
        let not_a_member = || Unstampable::NotAMember {
            directory: manifest_directory.to_path_buf(),
            root: root.clone(),
        };
        let within = match manifest_directory.strip_prefix(&root) {
            Ok(relative) => MemberDirectory::of_relative(relative),
            Err(_) => None,
        }
        .ok_or_else(not_a_member)?;
        let member = workspace
            .members()
            .find(|member| member.directory() == &within)
            .ok_or_else(not_a_member)?;
        let workspace_prefix = workspace_prefix(&self.member, &within)?;
        let reached = workspace.closure::<Build>(member);
        let mut stamped = stamped_paths(
            &workspace_prefix,
            std::iter::once(member.directory()).chain(reached.iter().map(Reached::directory)),
        );
        stamped.extend(
            reached
                .iter()
                .filter_map(|reached| workspace.inherited_from(reached))
                .filter_map(|inherited_from| workspace_prefix.joined(inherited_from.as_str()))
                .map(|inherited_from| inherited_from.manifest()),
        );
        Ok(stamped)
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

fn workspace_prefix(
    prefix: &str,
    member: &MemberDirectory,
) -> Result<MemberDirectory, Unstampable> {
    let above = || Unstampable::RootedAboveTheCheckout {
        prefix: prefix.to_owned(),
        member: member.clone(),
    };
    let placed = MemberDirectory::root().joined(prefix).ok_or_else(above)?;
    let rooted = match member.is_root() {
        true => Some(placed.as_str()),
        false => placed
            .as_str()
            .strip_suffix(member.as_str())
            .and_then(|rest| match rest {
                "" => Some(""),
                nested => nested.strip_suffix('/'),
            }),
    };
    rooted
        .and_then(|rooted| MemberDirectory::root().joined(rooted))
        .ok_or_else(above)
}

fn stamped_paths<'reached>(
    workspace_prefix: &MemberDirectory,
    directories: impl Iterator<Item = &'reached MemberDirectory>,
) -> BTreeSet<String> {
    directories
        .filter_map(|directory| workspace_prefix.joined(directory.as_str()))
        .map(|directory| match directory.is_root() {
            true => ".".to_owned(),
            false => directory.as_str().to_owned(),
        })
        .chain([workspace_prefix.beneath(LOCK), workspace_prefix.manifest()])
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
