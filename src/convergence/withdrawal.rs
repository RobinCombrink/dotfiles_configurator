use {
    crate::{
        convergence::{
            Lane, UnreadableReason,
            attribution::{Decided, UnreadClone},
            cargo_listing::{BinaryFileName, InstalledFrom, installed_crates},
        },
        desired_state::SourceTree,
        machine::{FileReadFailure, ReadMachine, RecordUntracking, WriteMachine},
        reporting::{Entry, EntryOutcome, RunReport},
    },
    anyhow::Result,
    configuration::{BinaryName, CrateVersion, GitHubRepository, PackageName, path_folding},
    git_names::Commit,
    std::{collections::BTreeSet, fmt::Display, path::PathBuf},
    url::Url,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InstallRecord {
    pub crate_name: PackageName,
    pub version: CrateVersion,
    pub source: Url,
    pub binary_files: Vec<BinaryFileName>,
}

impl InstallRecord {
    // 2026-10-05: `cargo uninstall` tells two records of one package apart only by the whole
    // specification `git+<source as cargo lists it>#<name>@<version>`; the bare `<name>@<version>`
    // is refused as ambiguous. cargo 1.99.0 on Windows 11.
    pub fn specification(&self) -> String {
        format!("git+{}#{}@{}", self.source, self.crate_name, self.version)
    }

    pub fn was_installed_from(&self, repository: &GitHubRepository) -> bool {
        self.source.host_str() == Some("github.com")
            && repository.is_at_url_path(self.source.path())
    }
}

pub fn install_records(listing: &str) -> Result<Vec<InstallRecord>, UnreadableReason> {
    let records = installed_crates(listing)?
        .into_iter()
        .filter_map(|installed| match installed.source {
            InstalledFrom::Git(source) => Some(InstallRecord {
                crate_name: installed.crate_name,
                version: installed.version,
                source: source.listed,
                binary_files: installed.binary_files,
            }),
            InstalledFrom::Registry | InstalledFrom::Path(_) => None,
        })
        .collect();
    Ok(records)
}

pub fn untracked(
    records: Vec<InstallRecord>,
    repositories: &[GitHubRepository],
) -> Vec<Withdrawal> {
    records
        .into_iter()
        .filter_map(|record| {
            let workspace = repositories
                .iter()
                .find(|repository| record.was_installed_from(repository))?
                .clone();
            Some(Withdrawal::Untrack { record, workspace })
        })
        .collect()
}

pub fn claimed_binary_files(listing: &str) -> BTreeSet<BinaryFileName> {
    listing
        .lines()
        .filter(|line| line.starts_with(char::is_whitespace))
        .filter_map(|line| BinaryFileName::named(line.trim()))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Withdrawal {
    // ADR 0046
    Remove {
        binary: BinaryName,
        workspace: SourceTree,
        commit: Commit,
    },
    // ADR 0046
    Untrack {
        record: InstallRecord,
        workspace: GitHubRepository,
    },
    // ADR 0005
    Unlink {
        link_path: PathBuf,
        target: PathBuf,
        repository: PathBuf,
    },
    // ADR 0063
    UnlinkUnmarked {
        link_path: PathBuf,
        target: PathBuf,
        marker: PathBuf,
    },
}

impl Withdrawal {
    pub fn lane(&self) -> Lane {
        match self {
            Withdrawal::Remove { .. } | Withdrawal::Untrack { .. } => Lane::Cargo,
            Withdrawal::Unlink { .. } | Withdrawal::UnlinkUnmarked { .. } => Lane::Instant,
        }
    }

    fn entry(&self) -> Entry {
        match self {
            Withdrawal::Remove { binary, .. } => Entry::removal(self.lane(), binary),
            Withdrawal::Untrack { record, .. } => Entry::removal(
                self.lane(),
                format!("cargo's record of {}", record.crate_name),
            ),
            Withdrawal::Unlink { link_path, .. } | Withdrawal::UnlinkUnmarked { link_path, .. } => {
                Entry::removal(self.lane(), link_path.display())
            }
        }
    }

    async fn enact(&self, machine: &impl WriteMachine) -> Result<()> {
        match self {
            Withdrawal::Remove { binary, .. } => {
                machine.remove_binary(&machine.cargo_binaries_directory().join(binary.file_name()))
            }
            Withdrawal::Untrack { record, .. } => {
                machine
                    .untrack_cargo_record(&RecordUntracking {
                        specification: record.specification(),
                        binary_files: record
                            .binary_files
                            .iter()
                            .map(BinaryFileName::to_string)
                            .collect(),
                    })
                    .await
            }
            Withdrawal::Unlink { link_path, .. } | Withdrawal::UnlinkUnmarked { link_path, .. } => {
                machine.remove_link(link_path)
            }
        }
    }
}

impl Display for Withdrawal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Withdrawal::Remove {
                binary,
                workspace,
                commit,
            } => write!(
                formatter,
                "{binary}, built from {commit} of {workspace}, which no member of a declared \
                 workspace declares"
            ),
            Withdrawal::Untrack { record, workspace } => write!(
                formatter,
                "cargo's record of {} {} from {workspace}, keeping its binaries, which answer \
                 for themselves by the commit they report",
                record.crate_name, record.version
            ),
            Withdrawal::Unlink {
                link_path,
                target,
                repository,
            } => write!(
                formatter,
                "the link {}, which nothing declares and whose target {} is gone from {}",
                link_path.display(),
                target.display(),
                repository.display()
            ),
            Withdrawal::UnlinkUnmarked {
                link_path,
                target,
                marker,
            } => write!(
                formatter,
                "the link {}, which nothing declares and whose target {} holds no {}",
                link_path.display(),
                target.display(),
                marker.display()
            ),
        }
    }
}

// ADR 0004
#[derive(Debug, Clone)]
pub enum UndecidedRemoval {
    CargoRecordsUnread(UnreadableReason),
    CloneUnread(UnreadClone),
    BinariesUnread(FileReadFailure),
    LinksUnread(FileReadFailure),
    SupersededImagesUnread(FileReadFailure),
}

impl Display for UndecidedRemoval {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UndecidedRemoval::CargoRecordsUnread(reason) => write!(
                formatter,
                "which binaries and cargo records to remove ({reason})"
            ),
            UndecidedRemoval::CloneUnread(UnreadClone { clone, impediment }) => write!(
                formatter,
                "which binaries to remove, since any may be built from the clone at {} \
                 ({impediment})",
                clone.display()
            ),
            UndecidedRemoval::BinariesUnread(failure) => {
                write!(formatter, "which binaries to remove ({failure})")
            }
            UndecidedRemoval::LinksUnread(failure) => {
                write!(formatter, "which dangling links to remove ({failure})")
            }
            UndecidedRemoval::SupersededImagesUnread(failure) => {
                write!(formatter, "which superseded images to remove ({failure})")
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct UndeclaredLinks {
    pub links: Vec<(PathBuf, PathBuf)>,
    pub unread: Vec<FileReadFailure>,
}

pub fn undeclared_links(
    directories: &BTreeSet<PathBuf>,
    declared_links: &[PathBuf],
    machine: &impl ReadMachine,
) -> UndeclaredLinks {
    let declared: BTreeSet<String> = declared_links
        .iter()
        .map(|link_path| path_folding::comparable(link_path))
        .collect();

    let mut beside = Vec::new();
    let mut unread = Vec::new();
    for directory in directories {
        match machine.directory_entries(directory) {
            Ok(entries) => beside.extend(entries),
            Err(failure) => unread.push(failure),
        }
    }

    let links = beside
        .into_iter()
        .filter(|candidate| !declared.contains(&path_folding::comparable(candidate)))
        .filter_map(|link_path| {
            machine
                .link_target(&link_path)
                .map(|target| (link_path, target))
        })
        .collect();
    UndeclaredLinks { links, unread }
}

pub fn dangling_links(
    directories: &BTreeSet<PathBuf>,
    declared_links: &[PathBuf],
    repositories: &BTreeSet<PathBuf>,
    machine: &impl ReadMachine,
) -> Decided {
    let UndeclaredLinks { links, unread } = undeclared_links(directories, declared_links, machine);
    let mut withdrawals: Vec<Withdrawal> = links
        .into_iter()
        .filter_map(|(link_path, target)| {
            let repository = repositories
                .iter()
                .find(|repository| target.starts_with(repository))?
                .clone();
            match machine.path_exists(&target) {
                true => None,
                false => Some(Withdrawal::Unlink {
                    link_path,
                    target,
                    repository,
                }),
            }
        })
        .collect();
    withdrawals.sort();
    withdrawals.dedup();
    Decided {
        withdrawals,
        undecided: unread
            .into_iter()
            .map(UndecidedRemoval::LinksUnread)
            .collect(),
        ..Decided::default()
    }
}

#[derive(Debug, Default)]
pub struct Withdrawn {
    pub removed: Vec<Withdrawal>,
    pub attempted: BTreeSet<Withdrawal>,
}

impl Withdrawn {
    pub fn and(mut self, other: Withdrawn) -> Withdrawn {
        self.removed.extend(other.removed);
        self.attempted.extend(other.attempted);
        self
    }
}

pub async fn withdraw(
    withdrawals: Vec<&Withdrawal>,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Withdrawn {
    let mut withdrawn = Withdrawn::default();
    for withdrawal in withdrawals {
        let entry = withdrawal.entry();
        let removed = report
            .converging(&entry, Box::pin(withdrawal.enact(machine)))
            .await;

        match removed {
            Ok(()) => {
                report.note(&format!("removed {withdrawal}"));
                report.entry_finished(&entry, EntryOutcome::Converged);
                withdrawn.removed.push(withdrawal.clone());
            }
            Err(error) => {
                let reason = format!("{error:#}");
                report.note(&format!("FAILED to remove {withdrawal}: {reason}"));
                report.entry_finished(&entry, EntryOutcome::Failed { reason });
            }
        }
        withdrawn.attempted.insert(withdrawal.clone());
    }
    withdrawn
}

#[cfg(test)]
mod tests;
