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
    cargo_workspace::{AtCommit, Fingerprint, Member, PinnedRepositories, Workspace},
    configuration::PackageName,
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
    let revision = tracked_commit_of(clone, &repository)?;
    let workspace = workspace_at(clone, &repository, &revision)?;
    let members_and_their_hosts = workspace
        .members()
        .map(|member| Ok((member, hosts_of(member)?)))
        .collect::<Result<Vec<_>, WorkspaceReadFailure>>()?;
    let members = installed_members_among(
        members_and_their_hosts,
        &workspace,
        &revision,
        cargo_home,
        report,
    )?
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

    let members = workspace.members().map(|member| (member, ()));
    Ok(
        installed_members_among(members, &workspace, commit, cargo_home, report)?
            .into_iter()
            .map(|(name, (), reading)| (name, reading.desired))
            .collect(),
    )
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

fn installed_members_among<'workspace, Carried>(
    members: impl IntoIterator<Item = (&'workspace Member, Carried)>,
    workspace: &Workspace<AtCommit>,
    commit: &Commit,
    cargo_home: &Path,
    report: &RunReport,
) -> Result<Vec<(PackageName, Carried, MemberReading)>, WorkspaceReadFailure> {
    let locked = workspace
        .locked()
        .map_err(|refusal| WorkspaceReadFailure::LockRefused(Arc::new(refusal)))?
        .ok_or_else(|| WorkspaceReadFailure::NoLock {
            commit: commit.clone(),
        })?;
    let pinned = PinnedRepositories::read_by(|commit| {
        let Some(repository) = fetched_by_cargo(cargo_home, commit)? else {
            return Ok(None);
        };
        pinned_in(&repository, commit).map_err(|error| {
            DatabaseFaults(vec![DatabaseFault::Unreadable {
                database: repository.git_directory().to_path_buf(),
                error,
            }])
        })
    });

    let installed = members
        .into_iter()
        .map(|(member, carried)| (member, carried, member.binaries()))
        .filter(|(_, _, binaries)| !binaries.is_empty())
        .map(|(member, carried, binaries)| {
            let reading = MemberReading {
                directory: PathBuf::from(member.directory().as_str()),
                desired: locked.fingerprint_of(member, &pinned),
                binaries,
            };
            (member.name().clone(), carried, reading)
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
