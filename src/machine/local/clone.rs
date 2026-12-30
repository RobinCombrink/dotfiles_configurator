use {
    crate::{
        configuration::{CloneDepth, GitCommit, GitReferenceName},
        machine::{
            HeldReason, Placement,
            clone_following::{CloneStanding, LocalHistory, OwnBranch},
            clone_reading::{CheckedOut, CloneHold, CloneReadFailure, HeadReading, OriginTip},
        },
    },
    anyhow::{Context as _, Result},
    git2::{
        BranchType, Direction, ErrorCode, FetchOptions, Oid, RemoteCallbacks, Repository,
        RepositoryState, StatusOptions,
        build::{CheckoutBuilder, RepoBuilder},
    },
    std::{
        fs,
        io::ErrorKind,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

const ORIGIN: &str = "origin";

fn open(clone_directory: &Path) -> Result<Repository, CloneReadFailure> {
    Repository::open(clone_directory).map_err(|error| CloneReadFailure::Unopened {
        clone: clone_directory.to_path_buf(),
        error: Arc::new(error),
    })
}

pub fn is_shallow(clone_directory: &Path) -> Result<bool, CloneReadFailure> {
    open(clone_directory).map(|clone| clone.is_shallow())
}

pub fn read_head(
    clone_directory: &Path,
    branch: &GitReferenceName,
    callbacks: RemoteCallbacks<'_>,
) -> Result<HeadReading, CloneReadFailure> {
    let repository = open(clone_directory)?;
    let head_unread = |error| CloneReadFailure::HeadUnread {
        clone: clone_directory.to_path_buf(),
        error: Arc::new(error),
    };

    let head = repository.head().map_err(head_unread)?;
    let commit = head.peel_to_commit().map_err(head_unread)?.id();
    let checked_out = match head.is_branch() {
        true => CheckedOut::Branch(GitReferenceName::from(
            String::from_utf8_lossy(head.shorthand_bytes()).into_owned(),
        )),
        false => CheckedOut::NoBranch,
    };
    let tip = tip_origin_lists(&repository, branch, callbacks)
        .map_err(|error| CloneReadFailure::OriginUnlisted {
            clone: clone_directory.to_path_buf(),
            error: Arc::new(error),
        })?
        .ok_or_else(|| CloneReadFailure::OriginHoldsNoBranch {
            clone: clone_directory.to_path_buf(),
            branch: branch.clone(),
        })?;

    Ok(HeadReading {
        checked_out,
        commit: named(commit),
        tip: match holds(&repository, commit, tip).map_err(head_unread)? {
            true => OriginTip::Held,
            false => OriginTip::Missing(named(tip)),
        },
    })
}

fn tip_origin_lists(
    repository: &Repository,
    branch: &GitReferenceName,
    callbacks: RemoteCallbacks<'_>,
) -> Result<Option<Oid>, git2::Error> {
    let mut origin = repository.find_remote(ORIGIN)?;
    let connection = origin.connect_auth(Direction::Fetch, Some(callbacks), None)?;
    let wanted = local_reference(branch);

    Ok(connection
        .list()?
        .iter()
        .find(|listed| listed.name() == wanted)
        .map(|listed| listed.oid()))
}

fn named(commit: Oid) -> GitCommit {
    GitCommit::try_from(commit.to_string().as_str()).expect("git2 writes a commit's full hash")
}

fn local_reference(branch: &GitReferenceName) -> String {
    format!("refs/heads/{branch}")
}

fn tracking_reference(branch: &GitReferenceName) -> String {
    format!("refs/remotes/{ORIGIN}/{branch}")
}

fn holds(repository: &Repository, commit: Oid, sought: Oid) -> Result<bool, git2::Error> {
    if commit == sought {
        return Ok(true);
    }

    match repository.find_commit(sought) {
        Ok(_) => repository.graph_descendant_of(commit, sought),
        Err(error) if error.code() == ErrorCode::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn make(
    url: &str,
    clone_directory: &Path,
    branch: Option<&GitReferenceName>,
    fetch_options: FetchOptions<'_>,
) -> Result<(), git2::Error> {
    let mut builder = RepoBuilder::new();
    if let Some(branch) = branch {
        builder.branch(branch.as_ref());
    }

    let created_by_the_clone = outermost_absent(clone_directory);
    builder
        .fetch_options(fetch_options)
        .clone(url, clone_directory)
        .map(|_| ())
        .inspect_err(|_| {
            if let Some(created) = created_by_the_clone {
                let _ = fs::remove_dir_all(created);
            }
        })
}

fn outermost_absent(clone_directory: &Path) -> Option<PathBuf> {
    [clone_directory.to_path_buf(), clone_directory.join(".git")]
        .into_iter()
        .find(|path| {
            path.symlink_metadata()
                .is_err_and(|error| error.kind() == ErrorKind::NotFound)
        })
}

// ADR 0059
pub fn follow(
    clone_directory: &Path,
    branch: &GitReferenceName,
    depth: Option<CloneDepth>,
    fetch: impl FnOnce(&str, Option<CloneDepth>) -> Result<()>,
) -> Result<Placement> {
    let repository = open(clone_directory)?;
    let unread = || format!("Could not read the clone at {}", clone_directory.display());

    let own = commit_of(&repository, &local_reference(branch)).with_context(unread)?;
    let standing = standing_of(&repository, branch, own).with_context(unread)?;
    let within = match standing.depth_to_fetch(clone_directory, branch, depth) {
        Ok(within) => within,
        Err(hold) => return Ok(held(hold)),
    };

    let tracked = tracking_reference(branch);
    fetch(&format!("+{}:{tracked}", local_reference(branch)), within)?;
    let tip = repository
        .refname_to_id(&tracked)
        .with_context(|| format!("The fetch of {branch} brought no such branch"))?;

    let own_branch = own_branch(&repository, own, tip).with_context(unread)?;
    let target = match own_branch.destination(branch, named(tip)) {
        Ok(destination) => Oid::from_str(destination.as_str())?,
        Err(hold) => return Ok(held(hold)),
    };

    if !checked_out(&repository, target)
        .with_context(|| format!("Could not check out {branch} at {target}"))?
    {
        return Ok(held(CloneHold::FilesInTheWay(
            clone_directory.to_path_buf(),
        )));
    }
    point_head_at(&repository, branch, own, target)
        .with_context(|| format!("Could not move {branch} to {target}"))?;

    Ok(Placement::Placed)
}

fn held(hold: CloneHold) -> Placement {
    Placement::Held(HeldReason::Clone(hold))
}

fn commit_of(repository: &Repository, reference: &str) -> Result<Option<Oid>, git2::Error> {
    match repository.find_reference(reference) {
        Ok(reference) => reference.peel_to_commit().map(|commit| Some(commit.id())),
        Err(error) if error.code() == ErrorCode::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn standing_of(
    repository: &Repository,
    branch: &GitReferenceName,
    own: Option<Oid>,
) -> Result<CloneStanding, git2::Error> {
    Ok(CloneStanding {
        has_unfinished_work: has_unfinished_work(repository)?,
        commit_on_no_reference: commit_on_no_reference(repository)?.map(named),
        is_checked_out_in_another_worktree: checked_out_in_another_worktree(repository, branch)?,
        history: match repository.is_shallow() {
            true => LocalHistory::Shallow,
            false => LocalHistory::Whole,
        },
        has_the_branch: own.is_some(),
    })
}

fn own_branch(
    repository: &Repository,
    own: Option<Oid>,
    tip: Oid,
) -> Result<OwnBranch, git2::Error> {
    let Some(own) = own else {
        return Ok(OwnBranch::Absent);
    };
    if holds(repository, own, tip)? {
        return Ok(OwnBranch::HoldsTheTip(named(own)));
    }

    Ok(match holds_commits_of_its_own(repository, own)? {
        true => OwnBranch::HoldsCommitsNothingElseHolds(named(own)),
        false => OwnBranch::BehindWithItsCommitsHeldElsewhere,
    })
}

fn has_unfinished_work(repository: &Repository) -> Result<bool, git2::Error> {
    if repository.state() != RepositoryState::Clean {
        return Ok(true);
    }

    let changed = repository.statuses(Some(StatusOptions::new().include_untracked(false)))?;
    Ok(!changed.is_empty())
}

fn commit_on_no_reference(repository: &Repository) -> Result<Option<Oid>, git2::Error> {
    if !repository.head_detached()? {
        return Ok(None);
    }

    let mut unreferenced = repository.revwalk()?;
    unreferenced.push_head()?;
    unreferenced.hide_glob("refs/*")?;
    unreferenced.next().transpose()
}

fn holds_commits_of_its_own(repository: &Repository, tip: Oid) -> Result<bool, git2::Error> {
    let mut only_here = repository.revwalk()?;
    only_here.push(tip)?;
    only_here.hide_glob("refs/tags/*")?;
    only_here.hide_glob("refs/remotes/*")?;
    only_here.next().transpose().map(|commit| commit.is_some())
}

fn checked_out_in_another_worktree(
    repository: &Repository,
    branch: &GitReferenceName,
) -> Result<bool, git2::Error> {
    let wanted = local_reference(branch);
    for name in repository.worktrees()?.iter().flatten() {
        let registered = repository.find_worktree(name)?;
        if registered.is_prunable(None)? {
            continue;
        }
        let worktree = Repository::open_from_worktree(&registered)?;
        if worktree.find_reference("HEAD")?.symbolic_target() == Some(wanted.as_str()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn checked_out(repository: &Repository, target: Oid) -> Result<bool, git2::Error> {
    let commit = repository.find_commit(target)?;
    let mut safely = CheckoutBuilder::new();
    safely.safe().overwrite_ignored(false);

    match repository.checkout_tree(commit.as_object(), Some(&mut safely)) {
        Ok(()) => Ok(true),
        Err(error) if error.code() == ErrorCode::Conflict => Ok(false),
        Err(error) => Err(error),
    }
}

fn point_head_at(
    repository: &Repository,
    branch: &GitReferenceName,
    own: Option<Oid>,
    target: Oid,
) -> Result<(), git2::Error> {
    let reference = local_reference(branch);
    match own {
        None => {
            repository.branch(branch.as_ref(), &repository.find_commit(target)?, false)?;
            track(repository, branch)?;
        }
        Some(_) => {
            repository
                .find_reference(&reference)?
                .set_target(target, "dotfiles_configurator: follow origin")?;
        }
    }

    repository.set_head(&reference)
}

fn track(repository: &Repository, branch: &GitReferenceName) -> Result<(), git2::Error> {
    let origin = repository.find_remote(ORIGIN)?;
    let source = local_reference(branch);
    if !origin
        .refspecs()
        .any(|refspec| refspec.direction() == Direction::Fetch && refspec.src_matches(&source))
    {
        repository
            .remote_add_fetch(ORIGIN, &format!("+{source}:{}", tracking_reference(branch)))?;
    }

    repository
        .find_branch(branch.as_ref(), BranchType::Local)?
        .set_upstream(Some(&format!("{ORIGIN}/{branch}")))
}
