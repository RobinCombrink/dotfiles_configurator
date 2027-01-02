use {
    crate::{
        convergence::{
            Impediment, UnreadableReason,
            member_currency::{Stamp, stamp_at},
            withdrawal::{UndecidedRemoval, Withdrawal, claimed_binary_files},
        },
        desired_state::SourceTree,
        machine::{
            FileReadFailure, INCOMING_EXTENSION, ReadMachine, SUPERSEDED_EXTENSION,
            workspace_reading::WorkspaceReadFailure,
        },
    },
    configuration::{BinaryName, Notice, UnattributedBinary},
    git_names::Commit,
    git_reading::{Presence, Unreadable},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    },
};

#[derive(Debug, Clone)]
pub enum Attribution {
    Attributed {
        workspace: SourceTree,
        commit: Commit,
    },
    NotInAnyClone {
        commit: Commit,
    },
    Undecided(Vec<UnreadClone>),
    Unstamped,
}

#[derive(Debug, Clone)]
pub struct UnreadClone {
    pub clone: PathBuf,
    pub impediment: Impediment,
}

#[derive(Debug, Clone)]
pub enum DeclaredClone {
    Read(SourceTree),
    Unread(UnreadClone),
}

pub(crate) fn attribution_of(
    stamp: &Stamp,
    clones: &[DeclaredClone],
    resolve_commit: impl Fn(&Path, &Commit) -> Result<Presence, Unreadable>,
) -> Attribution {
    let Stamp::Commit(commit) = stamp else {
        return Attribution::Unstamped;
    };
    let mut declared = Vec::new();
    let mut unread = Vec::new();
    for clone in clones {
        match clone {
            DeclaredClone::Read(workspace) => declared.push(workspace),
            DeclaredClone::Unread(clone) => unread.push(clone.clone()),
        }
    }
    if !unread.is_empty() {
        return Attribution::Undecided(unread);
    }

    for workspace in declared {
        match resolve_commit(workspace.directory(), commit) {
            Ok(Presence::Present) => {
                return Attribution::Attributed {
                    workspace: workspace.clone(),
                    commit: commit.clone(),
                };
            }
            Ok(Presence::NotACommit { .. } | Presence::Absent) => {}
            Err(error) => {
                let clone = workspace.directory().to_path_buf();
                unread.push(UnreadClone {
                    impediment: Impediment::ActualStateUnreadable(UnreadableReason::read_failed(
                        WorkspaceReadFailure::CloneUnreadable {
                            clone: clone.clone(),
                            error,
                        },
                    )),
                    clone,
                });
            }
        }
    }

    match unread.is_empty() {
        false => Attribution::Undecided(unread),
        true => Attribution::NotInAnyClone {
            commit: commit.clone(),
        },
    }
}

#[derive(Debug, Clone)]
pub struct UnclaimedBinary {
    pub binary: BinaryName,
    pub path: PathBuf,
    pub attribution: Attribution,
}

#[derive(Debug, Default)]
pub struct Decided {
    pub withdrawals: Vec<Withdrawal>,
    pub notices: Vec<Notice>,
    pub undecided: Vec<UndecidedRemoval>,
}

impl Decided {
    pub fn and(mut self, other: Decided) -> Decided {
        self.withdrawals.extend(other.withdrawals);
        self.notices.extend(other.notices);
        self.undecided.extend(other.undecided);
        self
    }
}

impl From<UndecidedRemoval> for Decided {
    fn from(undecided: UndecidedRemoval) -> Self {
        Self {
            undecided: vec![undecided],
            ..Self::default()
        }
    }
}

pub fn decided(unclaimed: Vec<UnclaimedBinary>, declared: &BTreeSet<BinaryName>) -> Decided {
    let unread: BTreeMap<&Path, &UnreadClone> = unclaimed
        .iter()
        .filter_map(|binary| match &binary.attribution {
            Attribution::Undecided(unread) => Some(unread),
            _ => None,
        })
        .flatten()
        .map(|unread| (unread.clone.as_path(), unread))
        .collect();
    if !unread.is_empty() {
        return Decided {
            undecided: unread
                .into_values()
                .cloned()
                .map(UndecidedRemoval::CloneUnread)
                .collect(),
            ..Decided::default()
        };
    }

    let mut decided = Decided::default();
    for UnclaimedBinary {
        binary,
        path,
        attribution,
    } in unclaimed
    {
        if declared.contains(&binary) {
            continue;
        }
        match attribution {
            Attribution::Attributed { workspace, commit } => {
                decided.withdrawals.push(Withdrawal::Remove {
                    binary,
                    workspace,
                    commit,
                });
            }
            Attribution::NotInAnyClone { commit } => {
                decided
                    .notices
                    .push(Notice::UnattributedBinary(UnattributedBinary {
                        path,
                        binary,
                        commit: commit.to_string(),
                    }));
            }
            Attribution::Undecided(_) | Attribution::Unstamped => {}
        }
    }
    decided
}

pub fn binary_named_by(file_name: &str) -> Option<BinaryName> {
    let left_by_a_write = Path::new(file_name).extension().is_some_and(|extension| {
        extension == SUPERSEDED_EXTENSION || extension == INCOMING_EXTENSION
    });
    if left_by_a_write {
        return None;
    }

    file_name
        .strip_suffix(std::env::consts::EXE_SUFFIX)
        .and_then(|stem| BinaryName::try_from(stem).ok())
}

pub fn unclaimed_binaries(
    listing: &str,
    clones: &[DeclaredClone],
    declared: &BTreeSet<BinaryName>,
    machine: &impl ReadMachine,
) -> Result<Vec<UnclaimedBinary>, FileReadFailure> {
    let claimed = claimed_binary_files(listing);
    let entries = machine.directory_entries(&machine.cargo_binaries_directory())?;

    let unclaimed = entries
        .into_iter()
        .filter_map(|path| {
            let file_name = path.file_name()?.to_str()?;
            if claimed.contains(file_name) {
                return None;
            }
            let binary = binary_named_by(file_name)?;
            if declared.contains(&binary) {
                return None;
            }
            let attribution = attribution_of(
                &stamp_at(&binary, &path, machine),
                clones,
                |clone, commit| machine.resolve_commit(clone, commit),
            );
            Some(UnclaimedBinary {
                binary,
                path,
                attribution,
            })
        })
        .collect();
    Ok(unclaimed)
}

#[cfg(test)]
mod tests;
