use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use git_names::status::{Change, UnreadableStatus, changes_in};
use non_empty::NonEmpty;

use crate::git_environment::{git_command, git_in};
use crate::worktree::{Unanswered, WorktreeRoot};
use crate::{Answered, ask, ask_feeding};

#[derive(Debug, thiserror::Error)]
pub enum Unhashed {
    #[error(transparent)]
    Unanswered(#[from] Unanswered),
    #[error("git named {blobs} blobs for {paths} paths")]
    Miscounted { blobs: usize, paths: usize },
}

fn survives_a_line(path: &Path) -> bool {
    let named = path.to_string_lossy();
    !named.starts_with('"') && !named.contains('\n') && !named.ends_with('\r')
}

pub fn blobs_of(root: &Path, paths: &[PathBuf]) -> Result<Vec<String>, Unhashed> {
    let (by_line, by_argument): (Vec<&PathBuf>, Vec<&PathBuf>) =
        paths.iter().partition(|path| survives_a_line(path));
    let mut from_lines = hashed_from_lines(root, &by_line)?.into_iter();
    let mut from_arguments = hashed_as_arguments(root, &by_argument)?.into_iter();
    let blobs: Vec<String> = paths
        .iter()
        .filter_map(|path| {
            if survives_a_line(path) {
                from_lines.next()
            } else {
                from_arguments.next()
            }
        })
        .collect();
    if blobs.len() != paths.len() {
        return Err(Unhashed::Miscounted {
            blobs: blobs.len(),
            paths: paths.len(),
        });
    }
    Ok(blobs)
}

fn hashed_from_lines(root: &Path, paths: &[&PathBuf]) -> Result<Vec<String>, Unhashed> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let named: String = paths
        .iter()
        .map(|path| format!("{}\n", path.to_string_lossy()))
        .collect();
    let arguments = ["hash-object", "--stdin-paths"];
    let mut hashing = git_command();
    hashing.arg("-C").arg(root).args(arguments);
    let answered = ask_feeding(&mut hashing, named.as_bytes()).map_err(Unanswered::from)?;
    blobs_said(answered, &arguments)
}

fn hashed_as_arguments(root: &Path, paths: &[&PathBuf]) -> Result<Vec<String>, Unhashed> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let arguments = ["hash-object", "--"];
    let mut hashing = git_command();
    hashing.arg("-C").arg(root).args(arguments).args(paths);
    let answered = ask(&mut hashing).map_err(Unanswered::from)?;
    blobs_said(answered, &arguments)
}

fn blobs_said(answered: Answered, arguments: &[&str]) -> Result<Vec<String>, Unhashed> {
    let answered = answered.required().map_err(Unanswered::from)?;
    let said = answered.said().map_err(Unanswered::not_text(arguments))?;
    Ok(said.lines().map(str::to_owned).collect())
}

#[derive(Debug, thiserror::Error)]
pub enum UncommittedUnread {
    #[error("git could not list this working tree's changes: {0}")]
    Unlisted(#[source] Unanswered),
    #[error("{0}")]
    Unreadable(#[source] UnreadableStatus),
    #[error("git could not name this working tree's content as the blobs it would commit: {0}")]
    Unhashed(#[source] Unhashed),
}

struct Read {
    uncommitted: Vec<Change>,
    unchanged: Vec<PathBuf>,
}

fn listed_in(root: &Path) -> Result<Vec<Change>, UncommittedUnread> {
    let arguments = ["status", "--porcelain=v2", "-uall", "-z"];
    let answered = git_in(root, &arguments)
        .map_err(|could_not_ask| UncommittedUnread::Unlisted(could_not_ask.into()))?
        .required()
        .map_err(|refused| UncommittedUnread::Unlisted(refused.into()))?;
    let said = answered.said().map_err(|not_text| {
        UncommittedUnread::Unlisted(Unanswered::not_text(&arguments)(not_text))
    })?;
    changes_in(said).map_err(UncommittedUnread::Unreadable)
}

fn read_in(root: &Path) -> Result<Read, UncommittedUnread> {
    let changes = listed_in(root)?;
    let hinging: Vec<(PathBuf, &str)> = changes
        .iter()
        .filter_map(|change| {
            change
                .unless_content_is()
                .map(|index_blob| (change.path().to_path_buf(), index_blob))
        })
        .collect();
    let paths: Vec<PathBuf> = hinging.iter().map(|(path, _)| path.clone()).collect();
    let blobs = blobs_of(root, &paths).map_err(UncommittedUnread::Unhashed)?;
    let unchanged: BTreeSet<PathBuf> = hinging
        .into_iter()
        .zip(blobs)
        .filter(|((_, index_blob), blob)| index_blob == blob)
        .map(|((path, _), _)| path)
        .collect();

    let uncommitted = changes
        .into_iter()
        .filter(|change| change.unless_content_is().is_none() || !unchanged.contains(change.path()))
        .collect();
    Ok(Read {
        uncommitted,
        unchanged: unchanged.into_iter().collect(),
    })
}

pub fn uncommitted_in(root: &Path) -> Result<Vec<Change>, UncommittedUnread> {
    Ok(read_in(root)?.uncommitted)
}

#[derive(Debug)]
pub enum Cleanliness {
    Clean,
    Uncommitted(NonEmpty<Change>),
}

impl Cleanliness {
    fn of(changes: Vec<Change>) -> Cleanliness {
        NonEmpty::from_vec(changes).map_or(Cleanliness::Clean, Cleanliness::Uncommitted)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CleanlinessUnread {
    #[error(transparent)]
    Unread(#[from] UncommittedUnread),
    #[error(
        "git could not stage the paths whose content is already their index blob ({0}), so its \
         own stat still reads them as changed"
    )]
    Unstaged(#[source] Unanswered),
}

pub fn cleanliness_once_staged(worktree: &WorktreeRoot) -> Result<Cleanliness, CleanlinessUnread> {
    let root = worktree.as_path();
    let read = read_in(root)?;
    if !read.uncommitted.is_empty() || read.unchanged.is_empty() {
        return Ok(Cleanliness::of(read.uncommitted));
    }
    staged(root, &read.unchanged).map_err(CleanlinessUnread::Unstaged)?;
    Ok(Cleanliness::of(listed_in(root)?))
}

fn staged(root: &Path, paths: &[PathBuf]) -> Result<(), Unanswered> {
    let named: String = paths
        .iter()
        .map(|path| format!("{}\0", path.to_string_lossy()))
        .collect();
    let mut staging = git_command();
    staging
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(root)
        .args(["add", "--pathspec-from-file=-", "--pathspec-file-nul"]);
    ask_feeding(&mut staging, named.as_bytes())?.required()?;
    Ok(())
}
