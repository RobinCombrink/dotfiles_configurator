use std::fmt;
use std::path::{Path, PathBuf};

const ORDINARY: &str = "1";
const MOVED: &str = "2";
const UNMERGED: &str = "u";
const UNTRACKED: &str = "?";
const UNCHANGED: char = '.';
const MODIFIED: char = 'M';
const RENAMED: char = 'R';
const COPIED: char = 'C';
const NOT_A_SUBMODULE: &str = "N...";
const REGULAR_FILE: &str = "100644";
const EXECUTABLE_FILE: &str = "100755";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Staging {
    pub staged: char,
    pub unstaged: char,
}

impl Staging {
    fn of(spelled: &str) -> Option<Staging> {
        let mut letters = spelled.chars();
        let (Some(staged), Some(unstaged), None) = (letters.next(), letters.next(), letters.next())
        else {
            return None;
        };
        Some(Staging { staged, unstaged })
    }

    fn is_unstaged_modification_alone(self) -> bool {
        self.staged == UNCHANGED && self.unstaged == MODIFIED
    }
}

impl fmt::Display for Staging {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let spelled = |letter: char| match letter {
            UNCHANGED => ' ',
            changed => changed,
        };
        write!(
            formatter,
            "{}{}",
            spelled(self.staged),
            spelled(self.unstaged)
        )
    }
}

/// One path `git status --porcelain=v2 -z` reports, as the change it names. An ordinary path
/// whose working-tree content alone differs from its index entry carries that entry's blob in
/// `unless_content_is`: it is a change only where its content, hashed as git would commit it,
/// is some other blob.
///
/// ```
/// use std::path::Path;
/// use git_names::status::changes_in;
///
/// let changes = changes_in(concat!(
///     "1 .M N... 100644 100644 100644 ",
///     "814f4a422927b82f5f8a43f8fab6d3839e3983f2 814f4a422927b82f5f8a43f8fab6d3839e3983f2 ",
///     "file.txt\0",
///     "2 R. N... 100644 100644 100644 ",
///     "814f4a422927b82f5f8a43f8fab6d3839e3983f2 814f4a422927b82f5f8a43f8fab6d3839e3983f2 ",
///     "R100 new.rs\0old.rs\0",
///     "? new file.txt\0",
/// ))
/// .expect("git's own status");
///
/// assert_eq!(
///     changes[0].unless_content_is(),
///     Some("814f4a422927b82f5f8a43f8fab6d3839e3983f2")
/// );
/// assert_eq!(changes[1].touched(), vec![Path::new("new.rs"), Path::new("old.rs")]);
/// assert_eq!(changes[2].touched(), vec![Path::new("new file.txt")]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Ordinary {
        staging: Staging,
        path: PathBuf,
        unless_content_is: Option<String>,
    },
    Renamed {
        staging: Staging,
        source: PathBuf,
        path: PathBuf,
    },
    Copied {
        staging: Staging,
        source: PathBuf,
        path: PathBuf,
    },
    Unmerged {
        staging: Staging,
        path: PathBuf,
    },
    Untracked {
        path: PathBuf,
    },
}

impl Change {
    pub fn path(&self) -> &Path {
        match self {
            Change::Ordinary { path, .. }
            | Change::Renamed { path, .. }
            | Change::Copied { path, .. }
            | Change::Unmerged { path, .. }
            | Change::Untracked { path } => path,
        }
    }

    pub fn touched(&self) -> Vec<&Path> {
        match self {
            Change::Renamed { source, path, .. } => vec![path, source],
            Change::Ordinary { .. }
            | Change::Copied { .. }
            | Change::Unmerged { .. }
            | Change::Untracked { .. } => vec![self.path()],
        }
    }

    pub fn unless_content_is(&self) -> Option<&str> {
        match self {
            Change::Ordinary {
                unless_content_is, ..
            } => unless_content_is.as_deref(),
            Change::Renamed { .. }
            | Change::Copied { .. }
            | Change::Unmerged { .. }
            | Change::Untracked { .. } => None,
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Change::Ordinary { staging, path, .. } | Change::Unmerged { staging, path } => {
                write!(formatter, "{staging} {}", path.display())
            }
            Change::Renamed {
                staging,
                source,
                path,
            }
            | Change::Copied {
                staging,
                source,
                path,
            } => write!(
                formatter,
                "{staging} {} -> {}",
                source.display(),
                path.display()
            ),
            Change::Untracked { path } => write!(formatter, "?? {}", path.display()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("git status printed a record this could not read: {record:?}")]
pub struct UnreadableStatus {
    pub record: String,
}

pub fn changes_in(said: &str) -> Result<Vec<Change>, UnreadableStatus> {
    let mut records = said.split('\0').filter(|record| !record.is_empty());
    let mut changes = Vec::new();
    while let Some(record) = records.next() {
        changes.push(change_of(record, &mut records)?);
    }
    Ok(changes)
}

fn change_of<'a>(
    record: &'a str,
    following: &mut impl Iterator<Item = &'a str>,
) -> Result<Change, UnreadableStatus> {
    let unreadable = || UnreadableStatus {
        record: record.to_owned(),
    };
    let (kind, fields) = record.split_once(' ').ok_or_else(unreadable)?;
    match kind {
        ORDINARY => {
            let fields: Vec<&str> = fields.splitn(8, ' ').collect();
            let [
                staging,
                submodule,
                _head_mode,
                index_mode,
                worktree_mode,
                _head_blob,
                index_blob,
                path,
            ] = fields.as_slice()
            else {
                return Err(unreadable());
            };
            let staging = Staging::of(staging).ok_or_else(unreadable)?;
            let content_alone = staging.is_unstaged_modification_alone()
                && *submodule == NOT_A_SUBMODULE
                && index_mode == worktree_mode
                && [REGULAR_FILE, EXECUTABLE_FILE].contains(index_mode);
            Ok(Change::Ordinary {
                staging,
                path: PathBuf::from(path),
                unless_content_is: content_alone.then(|| (*index_blob).to_owned()),
            })
        }
        MOVED => {
            let fields: Vec<&str> = fields.splitn(9, ' ').collect();
            let [staging, _, _, _, _, _, _, score, path] = fields.as_slice() else {
                return Err(unreadable());
            };
            let staging = Staging::of(staging).ok_or_else(unreadable)?;
            let source = PathBuf::from(following.next().ok_or_else(unreadable)?);
            let path = PathBuf::from(path);
            match score.chars().next() {
                Some(RENAMED) => Ok(Change::Renamed {
                    staging,
                    source,
                    path,
                }),
                Some(COPIED) => Ok(Change::Copied {
                    staging,
                    source,
                    path,
                }),
                _ => Err(unreadable()),
            }
        }
        UNMERGED => {
            let fields: Vec<&str> = fields.splitn(10, ' ').collect();
            let [staging, _, _, _, _, _, _, _, _, path] = fields.as_slice() else {
                return Err(unreadable());
            };
            Ok(Change::Unmerged {
                staging: Staging::of(staging).ok_or_else(unreadable)?,
                path: PathBuf::from(path),
            })
        }
        UNTRACKED => Ok(Change::Untracked {
            path: PathBuf::from(fields),
        }),
        _ => Err(unreadable()),
    }
}

#[cfg(test)]
mod tests;
