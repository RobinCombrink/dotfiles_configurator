use {
    crate::{
        machine::{
            local::clone::{opened, opened_if_cloned},
            workspace_reading::{
                MemberReading, TrackedMember, TrackedWorkspace, WorkspaceReadFailure,
            },
        },
        reporting::RunReport,
    },
    cargo_workspace::{
        AtCommit, Fingerprint, Locked, Member, PinnedRepositories, Readable, Source, Workspace,
    },
    configuration::{BinaryName, PackageName},
    git_names::Commit,
    git_reading::{Presence, Repository, Tracking, Unreadable},
    machine_manifest_document::{MemberHosts, MemberMetadata},
    std::{
        collections::{BTreeMap, BTreeSet},
        fs, io,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

pub fn read(
    clone: &Path,
    cargo_home: &Path,
    report: &RunReport,
) -> Result<Option<TrackedWorkspace>, WorkspaceReadFailure> {
    let Some(repository) = readable(clone, opened_if_cloned(clone))? else {
        return Ok(None);
    };
    let revision = commit_tracked_by(clone, readable(clone, repository.tracked_commit())?)?;
    let workspace = workspace_at(clone, &repository, &revision)?;
    let members = Installed::on_their_hosts(&workspace, &revision)?
        .fingerprinted(cargo_home, report)
        .into_iter()
        .map(|(name, hosts, reading)| (name, TrackedMember { hosts, reading }))
        .collect();

    Ok(Some(TrackedWorkspace { revision, members }))
}

fn hosts_of(member: &Member) -> Result<MemberHosts, WorkspaceReadFailure> {
    let metadata: MemberMetadata = member
        .metadata()
        .map_err(|refusal| WorkspaceReadFailure::MetadataRefused(Arc::new(refusal)))?
        .unwrap_or_default();
    Ok(metadata.dotfiles_configurator.hosts)
}

pub fn read_at(
    clone: &Path,
    commit: &Commit,
    cargo_home: &Path,
    report: &RunReport,
) -> Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure> {
    let repository = readable(clone, opened(clone))?;
    let workspace = workspace_at(clone, &repository, commit)?;

    Ok(Installed::whatever_their_hosts(&workspace, commit)?
        .fingerprinted(cargo_home, report)
        .into_iter()
        .map(|(name, (), reading)| (name, reading.desired))
        .collect())
}

pub fn resolve_commit(clone: &Path, commit: &Commit) -> Result<Presence, Unreadable> {
    opened(clone)?.presence(commit)
}

fn readable<Read>(
    clone: &Path,
    read: Result<Read, Unreadable>,
) -> Result<Read, WorkspaceReadFailure> {
    read.map_err(|error| WorkspaceReadFailure::CloneUnreadable {
        clone: clone.to_path_buf(),
        error,
    })
}

fn commit_tracked_by(clone: &Path, tracking: Tracking) -> Result<Commit, WorkspaceReadFailure> {
    match tracking {
        Tracking::Tracked { commit, .. } => Ok(commit),
        Tracking::Untracked(why) => Err(WorkspaceReadFailure::Untracked {
            clone: clone.to_path_buf(),
            why,
        }),
    }
}

struct InstalledMember<'workspace, Carried> {
    member: &'workspace Member,
    carried: Carried,
    binaries: BTreeSet<BinaryName>,
}

struct Installed<'workspace, S: Source, Carried> {
    locked: Locked<'workspace, S>,
    members: Vec<InstalledMember<'workspace, Carried>>,
}

impl<'workspace, S: Source> Installed<'workspace, S, MemberHosts> {
    fn on_their_hosts(
        workspace: &'workspace Workspace<S>,
        commit: &Commit,
    ) -> Result<Self, WorkspaceReadFailure> {
        let members = workspace
            .members()
            .map(|member| Ok((member, hosts_of(member)?)))
            .collect::<Result<Vec<_>, WorkspaceReadFailure>>()?;
        Self::among(members, workspace, commit)
    }
}

impl<'workspace, S: Source> Installed<'workspace, S, ()> {
    fn whatever_their_hosts(
        workspace: &'workspace Workspace<S>,
        commit: &Commit,
    ) -> Result<Self, WorkspaceReadFailure> {
        let members = workspace.members().map(|member| (member, ()));
        Self::among(members, workspace, commit)
    }
}

impl<'workspace, S: Source, Carried> Installed<'workspace, S, Carried> {
    fn among(
        members: impl IntoIterator<Item = (&'workspace Member, Carried)>,
        workspace: &'workspace Workspace<S>,
        commit: &Commit,
    ) -> Result<Self, WorkspaceReadFailure> {
        let locked = workspace
            .locked()
            .map_err(|refusal| WorkspaceReadFailure::LockRefused(Arc::new(refusal)))?
            .ok_or_else(|| WorkspaceReadFailure::NoLock {
                commit: commit.clone(),
            })?;
        let members = members
            .into_iter()
            .map(|(member, carried)| InstalledMember {
                member,
                carried,
                binaries: member.binaries(),
            })
            .filter(|installed| !installed.binaries.is_empty())
            .collect();
        Ok(Self { locked, members })
    }
}

impl<Carried> Installed<'_, AtCommit, Carried> {
    fn fingerprinted(
        self,
        cargo_home: &Path,
        report: &RunReport,
    ) -> Vec<(PackageName, Carried, MemberReading)> {
        let pinned = PinnedRepositories::read_by(|commit| pinned_workspace(cargo_home, commit));
        let members = self
            .members
            .into_iter()
            .map(|installed| {
                let reading = MemberReading {
                    directory: PathBuf::from(installed.member.directory().as_str()),
                    desired: self.locked.fingerprint_of(installed.member, &pinned),
                    binaries: installed.binaries,
                };
                (installed.member.name().clone(), installed.carried, reading)
            })
            .collect();
        for (pin, fault) in pinned.into_faults() {
            report.note(&format!(
                "what is pinned at {pin} is compared by that commit, because what cargo fetched \
                 of it could not be read: {fault}"
            ));
        }
        members
    }
}

fn workspace_at(
    clone: &Path,
    repository: &Repository,
    commit: &Commit,
) -> Result<Workspace<AtCommit>, WorkspaceReadFailure> {
    let not_held = |presence| WorkspaceReadFailure::NotACommitHere {
        commit: commit.clone(),
        presence,
    };
    match readable(clone, repository.presence(commit))? {
        Presence::Present => {}
        presence @ (Presence::NotACommit { .. } | Presence::Absent) => {
            return Err(not_held(presence));
        }
    }
    let tree =
        readable(clone, repository.tree(commit))?.ok_or_else(|| not_held(Presence::Absent))?;
    loaded(&tree)
}

fn loaded<Files: Readable>(files: Files) -> Result<Workspace<Files::Source>, WorkspaceReadFailure> {
    Workspace::load(files).map_err(|refusal| WorkspaceReadFailure::LoadRefused(Arc::new(refusal)))
}

#[derive(Debug, thiserror::Error)]
enum DatabaseFault {
    #[error("{} could not be listed: {error}", directory.display())]
    Unlisted {
        directory: PathBuf,
        error: io::Error,
    },
    #[error("{}: {error}", database.display())]
    Unreadable {
        database: PathBuf,
        error: Unreadable,
    },
}

#[derive(Debug, thiserror::Error)]
#[error("{}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))]
struct DatabaseFaults(Vec<DatabaseFault>);

fn pinned_workspace(
    cargo_home: &Path,
    commit: &Commit,
) -> Result<Option<Workspace<AtCommit>>, DatabaseFaults> {
    let found = databases_beneath(cargo_home)?.into_iter().map(|database| {
        let held = holding(&database, commit);
        (database, held)
    });
    let Some(repository) = first_holding(found)? else {
        return Ok(None);
    };
    pinned_in(&repository, commit).map_err(|error| {
        DatabaseFaults(vec![DatabaseFault::Unreadable {
            database: repository.git_directory().to_path_buf(),
            error,
        }])
    })
}

fn databases_beneath(cargo_home: &Path) -> Result<BTreeSet<PathBuf>, DatabaseFaults> {
    let directory = cargo_home.join("git").join("db");
    listed(&directory)
        .map_err(|error| DatabaseFaults(vec![DatabaseFault::Unlisted { directory, error }]))
}

fn first_holding<Held>(
    databases: impl IntoIterator<Item = (PathBuf, Result<Option<Held>, Unreadable>)>,
) -> Result<Option<Held>, DatabaseFaults> {
    let mut faults = Vec::new();
    for (database, found) in databases {
        match found {
            Ok(Some(held)) => return Ok(Some(held)),
            Ok(None) => {}
            Err(error) => faults.push(DatabaseFault::Unreadable { database, error }),
        }
    }
    match faults.is_empty() {
        true => Ok(None),
        false => Err(DatabaseFaults(faults)),
    }
}

fn pinned_in(
    repository: &Repository,
    commit: &Commit,
) -> Result<Option<Workspace<AtCommit>>, Unreadable> {
    match repository.tree(commit)? {
        Some(tree) => Workspace::unless_refused(&tree),
        None => Ok(None),
    }
}

fn listed(directory: &Path) -> io::Result<BTreeSet<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(error),
    };
    entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect()
}

fn holding(database: &Path, commit: &Commit) -> Result<Option<Repository>, Unreadable> {
    let repository = Repository::open_at(database)?;
    let held = repository.presence(commit)? == Presence::Present;
    Ok(held.then_some(repository))
}

#[cfg(test)]
mod tests;
