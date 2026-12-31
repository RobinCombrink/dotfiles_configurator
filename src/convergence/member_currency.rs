use {
    crate::{
        convergence::{Assessment, DriftReason, Finding},
        machine::{
            CommandOutput, FailedExit, ReadMachine, VersionReportFailure,
            environment_reading::SearchPathReading,
            workspace_reading::{
                Fingerprint, FingerprintDifference, WorkspaceReadFailure, WorkspaceReading,
            },
        },
    },
    configuration::{BinaryName, PackageName, path_folding},
    git_names::Commit,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::Display,
        path::{Path, PathBuf},
    },
};

const VERSION_ARGUMENT: &str = "--version";
const UNRECORDED_BUILD: &str = "unrecorded";
const COMMIT_LENGTH: usize = 40;

// ADR 0040
#[derive(Debug, Clone)]
pub enum OwnCopy {
    Absent,
    Current,
    Stale(Staleness),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Ours,
    Another(PathBuf),
    Nothing,
}

#[derive(Debug, Clone)]
pub enum Staleness {
    ContentDiffers(FingerprintDifference),
    NoSuchMemberAt(Commit),
    UnreadableCommit {
        commit: Commit,
        failure: WorkspaceReadFailure,
    },
    Unrecorded,
    Unreadable(UnreadableStamp),
}

impl Display for Staleness {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Staleness::ContentDiffers(difference) => Display::fmt(difference, formatter),
            Staleness::NoSuchMemberAt(commit) => {
                write!(
                    formatter,
                    "it reports {commit}, where the workspace held no such member"
                )
            }
            Staleness::UnreadableCommit { commit, failure } => write!(
                formatter,
                "it reports {commit}, which this clone cannot answer for: {failure}"
            ),
            Staleness::Unrecorded => {
                formatter.write_str("it reports a build that recorded no commit")
            }
            Staleness::Unreadable(stamp) => Display::fmt(stamp, formatter),
        }
    }
}

#[derive(Debug, Clone)]
pub enum UnreadableStamp {
    RequestFailed(FailedExit),
    NamesNoCommit { printed: String },
    RunFailed(VersionReportFailure),
}

impl Display for UnreadableStamp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UnreadableStamp::RequestFailed(failure) => {
                write!(formatter, "`{VERSION_ARGUMENT}` failed, {failure}")
            }
            UnreadableStamp::NamesNoCommit { printed } => write!(
                formatter,
                "it reports \"{printed}\" rather than its name and the commit it was built from"
            ),
            UnreadableStamp::RunFailed(failure) => Display::fmt(failure, formatter),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Stamp {
    Commit(Commit),
    Unrecorded,
    Unreadable(UnreadableStamp),
}

// 2026-10-05: `stop-gate --version` and `sweep --version` print `<name> <commit>` with the whole
// forty-character commit and exit 0, and a binary built without the stamp prints its package
// version instead, as `committed --version` printing `committed 1.1.11` does. Windows 11.
fn stamp_reported(binary: &BinaryName, output: &CommandOutput) -> Stamp {
    if !output.exited.succeeded() {
        return Stamp::Unreadable(UnreadableStamp::RequestFailed(FailedExit::from(output)));
    }

    let printed = output.standard_output.trim();
    let reported = printed
        .split_once(' ')
        .filter(|(name, _)| *name == binary.as_ref())
        .map(|(_, build)| build);
    match reported {
        Some(UNRECORDED_BUILD) => Stamp::Unrecorded,
        Some(build) if is_a_commit(build) => {
            Stamp::Commit(Commit::try_from(build).expect("a full commit"))
        }
        Some(_) | None => Stamp::Unreadable(UnreadableStamp::NamesNoCommit {
            printed: printed.to_owned(),
        }),
    }
}

fn is_a_commit(build: &str) -> bool {
    build.len() == COMMIT_LENGTH
        && build
            .chars()
            .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
}

fn stamp_of(binary: &BinaryName, machine: &impl ReadMachine) -> Option<Stamp> {
    let own_copy = machine.cargo_binaries_directory().join(binary.file_name());
    if !machine.path_exists(&own_copy) {
        return None;
    }

    Some(stamp_at(binary, &own_copy, machine))
}

pub(crate) fn stamp_at(binary: &BinaryName, path: &Path, machine: &impl ReadMachine) -> Stamp {
    match machine.report_version(path, &[VERSION_ARGUMENT.to_owned()]) {
        Ok(output) => stamp_reported(binary, &output),
        Err(failure) => Stamp::Unreadable(UnreadableStamp::RunFailed(failure)),
    }
}

pub type OwnCopies = BTreeMap<PackageName, Vec<(BinaryName, OwnCopy)>>;

pub fn own_copies_of(
    reading: &WorkspaceReading,
    repository_path: &Path,
    machine: &impl ReadMachine,
) -> OwnCopies {
    let stamps: BTreeMap<PackageName, Vec<(BinaryName, Option<Stamp>)>> = reading
        .members
        .iter()
        .map(|(crate_name, member)| {
            let stamps = member
                .binaries
                .iter()
                .map(|binary| (binary.clone(), stamp_of(binary, machine)))
                .collect();
            (crate_name.clone(), stamps)
        })
        .collect();

    let stamped_commits: BTreeSet<&Commit> = stamps
        .values()
        .flatten()
        .filter_map(|(_, stamp)| match stamp {
            Some(Stamp::Commit(commit)) if *commit != reading.revision => Some(commit),
            Some(_) | None => None,
        })
        .collect();
    let builds: BTreeMap<Commit, Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure>> =
        stamped_commits
            .into_iter()
            .map(|commit| {
                let members = machine.read_cargo_workspace_at(repository_path, commit);
                (commit.clone(), members)
            })
            .collect();

    stamps
        .into_iter()
        .map(|(crate_name, stamps)| {
            let desired = &reading.members[&crate_name].desired;
            let own_copies = stamps
                .into_iter()
                .map(|(binary, stamp)| {
                    let own_copy = match stamp {
                        None => OwnCopy::Absent,
                        Some(Stamp::Commit(commit)) if commit == reading.revision => {
                            OwnCopy::Current
                        }
                        Some(Stamp::Commit(commit)) => {
                            built_at(&commit, &crate_name, desired, &builds)
                        }
                        Some(Stamp::Unrecorded) => OwnCopy::Stale(Staleness::Unrecorded),
                        Some(Stamp::Unreadable(stamp)) => {
                            OwnCopy::Stale(Staleness::Unreadable(stamp))
                        }
                    };
                    (binary, own_copy)
                })
                .collect();
            (crate_name, own_copies)
        })
        .collect()
}

fn built_at(
    commit: &Commit,
    crate_name: &PackageName,
    desired: &Fingerprint,
    builds: &BTreeMap<Commit, Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure>>,
) -> OwnCopy {
    let members = match &builds[commit] {
        Ok(members) => members,
        Err(failure) => {
            return OwnCopy::Stale(Staleness::UnreadableCommit {
                commit: commit.clone(),
                failure: failure.clone(),
            });
        }
    };

    match members.get(crate_name) {
        None => OwnCopy::Stale(Staleness::NoSuchMemberAt(commit.clone())),
        Some(built) => match desired.difference_from(built) {
            None => OwnCopy::Current,
            Some(difference) => OwnCopy::Stale(Staleness::ContentDiffers(difference)),
        },
    }
}

pub fn resolution_of(
    binary: &BinaryName,
    search_path: &SearchPathReading,
    machine: &impl ReadMachine,
) -> Resolution {
    let own_copy = machine.cargo_binaries_directory().join(binary.file_name());
    match search_path.resolving(&binary.file_name(), |candidate| {
        machine.path_exists(candidate)
    }) {
        None => Resolution::Nothing,
        Some(resolved)
            if path_folding::comparable(&resolved) == path_folding::comparable(&own_copy) =>
        {
            Resolution::Ours
        }
        Some(resolved) => Resolution::Another(resolved),
    }
}

#[derive(Debug, Clone)]
pub enum CopyDrift {
    Absent,
    Stale(Staleness),
}

#[derive(Debug, Clone)]
pub struct BinaryDrift {
    pub binary: BinaryName,
    pub copy: CopyDrift,
    pub shadowed_by: Option<PathBuf>,
}

impl Display for BinaryDrift {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.copy {
            CopyDrift::Absent => write!(formatter, "{} is absent", self.binary)?,
            CopyDrift::Stale(staleness) => {
                write!(formatter, "{} is stale: {staleness}", self.binary)?;
            }
        }
        match &self.shadowed_by {
            None => Ok(()),
            Some(path) => write!(formatter, ", and is shadowed by {}", path.display()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchPathFinding {
    Shadowed { binary: BinaryName, by: PathBuf },
    Unresolved { binary: BinaryName },
}

impl Display for SearchPathFinding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchPathFinding::Shadowed { binary, by } => {
                write!(formatter, "{binary} is shadowed by {}", by.display())
            }
            SearchPathFinding::Unresolved { binary } => {
                write!(formatter, "nothing on PATH resolves {binary}")
            }
        }
    }
}

pub fn judged(binaries: impl IntoIterator<Item = (BinaryName, OwnCopy, Resolution)>) -> Assessment {
    let mut installs = Vec::new();
    let mut findings = Vec::new();
    for (binary, own_copy, resolution) in binaries {
        let copy = match own_copy {
            OwnCopy::Current => {
                match resolution {
                    Resolution::Ours => {}
                    Resolution::Another(by) => {
                        findings.push(SearchPathFinding::Shadowed { binary, by });
                    }
                    Resolution::Nothing => {
                        findings.push(SearchPathFinding::Unresolved { binary });
                    }
                }
                continue;
            }
            OwnCopy::Absent => CopyDrift::Absent,
            OwnCopy::Stale(staleness) => CopyDrift::Stale(staleness),
        };
        let shadowed_by = match resolution {
            Resolution::Another(path) => Some(path),
            Resolution::Ours | Resolution::Nothing => None,
        };
        installs.push(BinaryDrift {
            binary,
            copy,
            shadowed_by,
        });
    }

    if !installs.is_empty() {
        return Assessment::Drifted(DriftReason::OwnCopies {
            installs,
            on_search_path: findings,
        });
    }
    if !findings.is_empty() {
        return Assessment::Found(Finding::OnSearchPath(findings));
    }
    Assessment::Converged
}

#[cfg(test)]
mod tests;
