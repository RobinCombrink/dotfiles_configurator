use {
    crate::{
        machine::{
            local::clone::{opened, opened_if_cloned},
            workspace_reading::{MemberReading, WorkspaceReadFailure, WorkspaceReading},
        },
        reporting::RunReport,
    },
    cargo_workspace::{AtCommit, Fingerprint, Member, PinnedRepositories, Workspace},
    configuration::{BinaryName, PackageName},
    git_names::Commit,
    git_reading::{Presence, Repository, Tracking, Unreadable},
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
) -> Result<Option<WorkspaceReading>, WorkspaceReadFailure> {
    let Some(repository) = readable(clone, opened_if_cloned(clone))? else {
        return Ok(None);
    };
    let revision = tracked_commit_of(clone, &repository)?;
    let members = members_at(clone, &repository, &revision, cargo_home, report)?
        .into_iter()
        .map(|installed| (installed.name, installed.reading))
        .collect();

    Ok(Some(WorkspaceReading { revision, members }))
}

pub fn read_at(
    clone: &Path,
    commit: &Commit,
    cargo_home: &Path,
    report: &RunReport,
) -> Result<BTreeMap<PackageName, Fingerprint>, WorkspaceReadFailure> {
    let repository = readable(clone, opened(clone))?;

    Ok(members_at(clone, &repository, commit, cargo_home, report)?
        .into_iter()
        .map(|installed| (installed.name, installed.reading.desired))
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

fn tracked_commit_of(
    clone: &Path,
    repository: &Repository,
) -> Result<Commit, WorkspaceReadFailure> {
    match readable(clone, repository.tracked_commit())? {
        Tracking::Tracked { commit, .. } => Ok(commit),
        Tracking::Untracked(why) => Err(WorkspaceReadFailure::Untracked {
            clone: clone.to_path_buf(),
            why,
        }),
    }
}

struct InstalledMember {
    name: PackageName,
    reading: MemberReading,
}

fn members_at(
    clone: &Path,
    repository: &Repository,
    commit: &Commit,
    cargo_home: &Path,
    report: &RunReport,
) -> Result<Vec<InstalledMember>, WorkspaceReadFailure> {
    let workspace = workspace_at(clone, repository, commit)?;
    let locked = workspace
        .locked()
        .map_err(|refusal| WorkspaceReadFailure::LockRefused(Arc::new(refusal)))?
        .ok_or_else(|| WorkspaceReadFailure::NoLock {
            commit: commit.clone(),
        })?;
    let pinned = PinnedRepositories::read_by(|commit| fetched_by_cargo(cargo_home, commit));

    let installed = installed_members_of(&workspace)
        .map(|(member, binaries)| InstalledMember {
            name: member.name().clone(),
            reading: MemberReading {
                directory: PathBuf::from(member.directory().as_str()),
                desired: locked.fingerprint_of(member, &pinned),
                binaries,
            },
        })
        .collect();
    for (pin, fault) in pinned.into_faults() {
        report.note(&format!(
            "what is pinned at {pin} is compared by that commit, because what cargo fetched of it \
             could not be read: {fault}"
        ));
    }
    Ok(installed)
}

fn installed_members_of(
    workspace: &Workspace<AtCommit>,
) -> impl Iterator<Item = (&Member, BTreeSet<BinaryName>)> {
    workspace
        .members()
        .map(|member| (member, member.binaries()))
        .filter(|(_, binaries)| !binaries.is_empty())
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
    Workspace::load(&tree).map_err(|refusal| WorkspaceReadFailure::LoadRefused(Arc::new(refusal)))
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

fn fetched_by_cargo(
    cargo_home: &Path,
    commit: &Commit,
) -> Result<Option<Repository>, DatabaseFaults> {
    let directory = cargo_home.join("git").join("db");
    let databases = listed(&directory)
        .map_err(|error| DatabaseFaults(vec![DatabaseFault::Unlisted { directory, error }]))?;

    let mut faults = Vec::new();
    for database in databases {
        match holding(&database, commit) {
            Ok(Some(repository)) => return Ok(Some(repository)),
            Ok(None) => {}
            Err(error) => faults.push(DatabaseFault::Unreadable { database, error }),
        }
    }
    match faults.is_empty() {
        true => Ok(None),
        false => Err(DatabaseFaults(faults)),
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
