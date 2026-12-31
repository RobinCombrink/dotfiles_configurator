use {
    crate::{
        convergence::{Assessment, DriftReason, Finding},
        machine::{
            ReadMachine, VERSION_ARGUMENT, VersionReportFailure,
            environment_reading::SearchPathReading,
            workspace_reading::{WorkspaceReadFailure, WorkspaceReading},
        },
    },
    configuration::{BinaryName, PackageName, path_folding},
    member_currency::StampedMember,
    std::{
        collections::BTreeMap,
        fmt::Display,
        path::{Path, PathBuf},
    },
};

pub type Stamp = member_currency::Stamp<VersionReportFailure>;
pub type OwnCopy = member_currency::OwnCopy<VersionReportFailure, WorkspaceReadFailure>;
pub type CopyDrift = member_currency::CopyDrift<VersionReportFailure, WorkspaceReadFailure>;
pub type OwnCopies = BTreeMap<PackageName, BTreeMap<BinaryName, OwnCopy>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Ours,
    Another(PathBuf),
    Nothing,
}

fn stamp_of(binary: &BinaryName, machine: &impl ReadMachine) -> Option<Stamp> {
    let own_copy = machine.cargo_binaries_directory().join(binary.file_name());
    if !machine.path_exists(&own_copy) {
        return None;
    }

    Some(stamp_at(binary, &own_copy, machine))
}

pub(crate) fn stamp_at(binary: &BinaryName, path: &Path, machine: &impl ReadMachine) -> Stamp {
    let asked = machine.report_version(path, &[VERSION_ARGUMENT.to_owned()]);
    Stamp::reported_by(binary, asked.map(|output| output.standard_output))
}

pub fn own_copies_of(
    reading: &WorkspaceReading,
    repository_path: &Path,
    machine: &impl ReadMachine,
) -> OwnCopies {
    let members = reading
        .members
        .iter()
        .map(|(crate_name, member)| {
            let stamped = StampedMember {
                desired: &member.desired,
                binaries: member
                    .binaries
                    .iter()
                    .map(|binary| (binary.clone(), stamp_of(binary, machine)))
                    .collect(),
            };
            (crate_name.clone(), stamped)
        })
        .collect();

    member_currency::own_copies_of(&reading.revision, members, |commit| {
        machine.read_cargo_workspace_at(repository_path, commit)
    })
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
pub struct BinaryDrift {
    pub binary: BinaryName,
    pub copy: CopyDrift,
    pub shadowed_by: Option<PathBuf>,
}

impl Display for BinaryDrift {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} is {}", self.binary, self.copy)?;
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
            OwnCopy::Drifted(drift) => drift,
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
