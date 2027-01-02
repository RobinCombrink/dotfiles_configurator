use {
    crate::machine::{
        clone_fetching::{FetchFailure, FetchFailureCause, FetchOutcome},
        gix_failure::GixFailure,
        local::{clone::opened_if_cloned, finished},
    },
    address::{names, without_credentials},
    clock::{Clock, Deadline, SystemClock},
    configuration::{CloneDepth, GitHubRepository, RepositoryClone},
    git_names::{BranchName, RefName},
    git_reading::{Tracking, Unreadable},
    gix::{
        NestedProgress,
        bstr::{BStr, BString, ByteSlice},
        clone::PrepareFetch,
        config::{File, Source},
        create, open,
        protocol::transport::client::blocking_io::http::{self, options::FollowRedirects},
        refs::{Category, FullNameRef},
        remote::{
            Direction,
            fetch::{Shallow, Status, Tags},
            ref_map,
        },
    },
    std::{
        fs::{self, DirEntry},
        io::{self, ErrorKind},
        path::{Path, PathBuf},
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    },
    tokio::task::JoinHandle,
};

mod address;
mod configured;
mod credential;

pub use {
    configured::GitConfiguration,
    credential::{Credential, UnreadToken},
};

const ORIGIN: &str = "origin";
const THIS_REPOSITORY: &str = ".";
const ORIGIN_URL: &str = "remote.origin.url";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloneHistory {
    Whole,
    Commits(CloneDepth),
}

impl From<&RepositoryClone> for CloneHistory {
    fn from(clone: &RepositoryClone) -> Self {
        match clone.depth {
            None => CloneHistory::Whole,
            Some(depth) => CloneHistory::Commits(depth),
        }
    }
}

impl From<CloneHistory> for Shallow {
    fn from(history: CloneHistory) -> Self {
        match history {
            CloneHistory::Whole => Shallow::NoChange,
            CloneHistory::Commits(depth) => match i32::try_from(depth.commits().get()) {
                Ok(_) => Shallow::DepthAtRemote(depth.commits()),
                Err(_) => Shallow::undo(),
            },
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CloneFailure {
    #[error("its folder could not be created")]
    FolderUncreated(#[source] io::Error),
    #[error("the line endings this machine's git configuration sets could not be read")]
    LineEndingsUnread(#[source] GixFailure),
    #[error(transparent)]
    Gix(GixFailure),
    #[error("the address it was cloned from could not be kept")]
    OriginUnwritten(#[source] io::Error),
    #[error("{unwritten} of its files could not be checked out, the first {path}")]
    PartlyCheckedOut {
        unwritten: usize,
        path: String,
        #[source]
        error: GixFailure,
    },
}

impl From<gix::Error> for CloneFailure {
    fn from(error: gix::Error) -> Self {
        CloneFailure::Gix(GixFailure::from(error))
    }
}

#[derive(Debug)]
pub struct LeftBehind {
    pub path: PathBuf,
    pub error: io::Error,
}

impl LeftBehind {
    fn unless_removed(path: &Path, removed: io::Result<()>) -> Option<Self> {
        match removed {
            Ok(()) => None,
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => Some(Self {
                path: path.to_path_buf(),
                error,
            }),
        }
    }
}

#[derive(Debug)]
pub struct FailedClone {
    pub failure: CloneFailure,
    pub left_behind: Vec<LeftBehind>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewClone<'run> {
    pub url: &'run str,
    pub directory: &'run Path,
    pub history: CloneHistory,
}

pub fn clone<P>(
    new: NewClone<'_>,
    configuration: &GitConfiguration,
    credential: &Credential,
    progress: P,
) -> Result<(), FailedClone>
where
    P: NestedProgress,
    P::SubProgress: 'static,
{
    undone_where_it_fails(new.directory, || {
        cloned_into(new, configuration, credential, progress)
    })
}

fn undone_where_it_fails(
    clone_directory: &Path,
    cloning: impl FnOnce() -> Result<(), CloneFailure>,
) -> Result<(), FailedClone> {
    let before = Before::of(clone_directory);
    cloning().map_err(|failure| FailedClone {
        failure,
        left_behind: before.restored(clone_directory),
    })
}

fn waiting_however_long_it_takes() -> http::Options {
    let backend = http::reqwest::Options {
        configure_client: Some(Box::new(|client| Ok(client.timeout(None::<Duration>)))),
        configure_request: None,
    };
    http::Options {
        follow_redirects: FollowRedirects::All,
        backend: Some(Arc::new(Mutex::new(backend))),
        ..http::Options::default()
    }
}

fn cloned_into<P>(
    new: NewClone<'_>,
    configuration: &GitConfiguration,
    credential: &Credential,
    mut progress: P,
) -> Result<(), CloneFailure>
where
    P: NestedProgress,
    P::SubProgress: 'static,
{
    let NewClone {
        url,
        directory: clone_directory,
        history,
    } = new;
    if let Some(parent) = clone_directory.parent() {
        fs::create_dir_all(parent).map_err(CloneFailure::FolderUncreated)?;
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "machine::local::git is the one place the configurator clones a repository"
    )]
    let preparing = PrepareFetch::new(
        url,
        clone_directory,
        create::Kind::WithWorktree,
        create::Options::default(),
        open::Options::isolated(),
    )?;
    let line_endings = match configuration.line_endings(&clone_directory.join(".git")) {
        Ok(line_endings) => line_endings,
        Err(error) => {
            drop(preparing.persist());
            return Err(CloneFailure::LineEndingsUnread(GixFailure::from(error)));
        }
    };
    let credential = credential.clone();
    let preparing = preparing
        .with_in_memory_config_overrides(line_endings)
        .with_shallow(Shallow::from(history))
        .configure_connection(move |connection| {
            connection
                .set_credentials(credential.answering())
                .set_transport_options(Box::new(waiting_however_long_it_takes()));
            Ok(())
        });
    let mut preparing = match history {
        CloneHistory::Whole => preparing,
        CloneHistory::Commits(_) => {
            preparing.configure_remote(|remote| Ok(remote.with_fetch_tags(Tags::Included)))
        }
    };

    let never = AtomicBool::new(false);
    let mut checking_out = match preparing.fetch_then_checkout(&mut progress, &never) {
        Ok((checking_out, _)) => checking_out,
        Err(error) => {
            drop(preparing.persist());
            return Err(CloneFailure::from(error));
        }
    };
    match checking_out.main_worktree(progress, &never) {
        Ok((made, checked_out)) => {
            wholly(checked_out)?;
            naming_its_origin(&made, url)
        }
        Err(error) => {
            drop(checking_out.persist());
            Err(CloneFailure::from(error))
        }
    }
}

fn naming_its_origin(made: &gix::Repository, url: &str) -> Result<(), CloneFailure> {
    let path = made.git_dir().join("config");
    let mut configuration = File::from_path_no_includes(path.clone(), Source::Local)?;
    let replaced = configuration.set_raw_value(ORIGIN_URL, url)?;
    if replaced.is_some_and(|replaced| replaced == url) {
        return Ok(());
    }
    fs::write(path, configuration.to_bstring()).map_err(CloneFailure::OriginUnwritten)
}

fn wholly(checked_out: gix::worktree::state::checkout::Outcome) -> Result<(), CloneFailure> {
    let unwritten = checked_out.errors.len();
    match checked_out.errors.into_iter().next() {
        None => Ok(()),
        Some(first) => Err(CloneFailure::PartlyCheckedOut {
            unwritten,
            path: first.path.to_string(),
            error: GixFailure::from(first.error),
        }),
    }
}

enum Before {
    Absent { absent_above: Vec<PathBuf> },
    Empty,
    Holding,
}

impl Before {
    fn of(clone_directory: &Path) -> Self {
        if is_absent(clone_directory) {
            return Before::Absent {
                absent_above: clone_directory
                    .ancestors()
                    .skip(1)
                    .take_while(|above| is_absent(above))
                    .map(Path::to_path_buf)
                    .collect(),
            };
        }
        match fs::read_dir(clone_directory).map(|mut held| held.next().is_none()) {
            Ok(true) => Before::Empty,
            Ok(false) | Err(_) => Before::Holding,
        }
    }

    fn restored(&self, clone_directory: &Path) -> Vec<LeftBehind> {
        match self {
            Before::Absent { absent_above } => {
                let mut left_behind = emptied(clone_directory);
                left_behind.extend(LeftBehind::unless_removed(
                    clone_directory,
                    fs::remove_dir(clone_directory),
                ));
                left_behind.extend(absent_above.iter().filter_map(|above| {
                    LeftBehind::unless_removed(above, removed_unless_it_holds_something(above))
                }));
                left_behind
            }
            Before::Empty => emptied(clone_directory),
            Before::Holding => Vec::new(),
        }
    }
}

fn is_absent(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

fn removed_unless_it_holds_something(directory: &Path) -> io::Result<()> {
    match fs::remove_dir(directory) {
        Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => Ok(()),
        removed => removed,
    }
}

fn emptied(directory: &Path) -> Vec<LeftBehind> {
    let unread = |error| LeftBehind::unless_removed(directory, Err(error));
    let held = match fs::read_dir(directory) {
        Ok(held) => held,
        Err(error) => return Vec::from_iter(unread(error)),
    };
    held.filter_map(|entry| match entry {
        Ok(entry) => LeftBehind::unless_removed(&entry.path(), removed_whole(&entry)),
        Err(error) => unread(error),
    })
    .collect()
}

fn removed_whole(entry: &DirEntry) -> io::Result<()> {
    let path = entry.path();
    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
        return fs::remove_dir_all(path);
    }
    fs::remove_file(&path).or_else(|as_a_file| {
        fs::remove_dir(&path).map_err(|as_a_folder| match as_a_folder.kind() {
            ErrorKind::NotADirectory => as_a_file,
            _ => as_a_folder,
        })
    })
}

#[derive(Debug, Clone)]
pub struct Allowance {
    deadline: Deadline,
    interrupted: Arc<AtomicBool>,
}

impl Allowance {
    pub fn until(deadline: Deadline) -> Self {
        Self {
            deadline,
            interrupted: Arc::default(),
        }
    }

    pub async fn held_to<Output>(&self, mut work: JoinHandle<Output>) -> Output {
        if let Some(left) = self.left() {
            tokio::select! {
                joined = &mut work => return finished(joined),
                () = tokio::time::sleep(left) => {}
            }
        }
        self.interrupted.store(true, Ordering::Relaxed);
        finished(work.await)
    }

    fn left(&self) -> Option<Duration> {
        self.deadline.remaining(SystemClock.instant())
    }

    fn of_each_request(&self) -> http::Options {
        let allowance = self.clone();
        let backend = http::reqwest::Options {
            configure_client: None,
            configure_request: Some(Box::new(move |request| {
                *request.timeout_mut() = Some(allowance.left().unwrap_or(Duration::ZERO));
                Ok(())
            })),
        };
        http::Options {
            follow_redirects: FollowRedirects::All,
            backend: Some(Arc::new(Mutex::new(backend))),
            ..http::Options::default()
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeclaredClone<'run> {
    pub directory: &'run Path,
    pub repository: &'run GitHubRepository,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedBranch {
    branch: BranchName,
    upstream: RefName,
}

impl TrackedBranch {
    pub fn of(declared: DeclaredClone<'_>) -> Result<Option<Self>, FetchFailure> {
        let tracking = opened_if_cloned(declared.directory)
            .and_then(|clone| clone.map(|clone| clone.tracked_commit()).transpose());
        Self::told_by(tracking)
            .map_err(|unread| unopened(declared, gix::Error::from_error(TrackingUnread(unread))))
    }

    fn told_by(tracking: Result<Option<Tracking>, Unreadable>) -> Result<Option<Self>, Unreadable> {
        Ok(match tracking? {
            Some(Tracking::Tracked {
                branch, upstream, ..
            }) => Some(Self { branch, upstream }),
            Some(Tracking::Untracked(_)) | None => None,
        })
    }

    fn forced_refspec(&self, clone: &gix::Repository) -> gix::Result<String> {
        let local = self.branch.local_reference();
        let local = <&FullNameRef>::try_from(local.as_str()).map_err(gix::Error::from_error)?;
        let merged = clone
            .branch_remote_ref_name(local, Direction::Fetch)
            .ok_or_else(|| {
                gix::Error::from_error(gix::error::validation(format!(
                    "the branch {} names no branch of its remote to merge",
                    self.branch
                )))
            })??;
        Ok(format!("+{}:{}", merged.as_bstr(), self.upstream))
    }
}

pub fn fetch<P>(
    declared: DeclaredClone<'_>,
    tracked: &TrackedBranch,
    allowance: &Allowance,
    credential: impl FnOnce() -> Result<Credential, FetchFailureCause>,
    progress: P,
) -> FetchOutcome
where
    P: NestedProgress,
    P::SubProgress: 'static,
{
    let fetched = reopened(declared).and_then(|clone| {
        let followed = remote_of(&clone, tracked.branch.as_str().into());
        let reached = Reached::in_clone(&clone, followed.as_bstr(), declared)?;
        if allowance.left().is_none() {
            return Err(reached.failed(declared, FetchFailureCause::Deadline));
        }
        let credential = match credential() {
            Ok(credential) => credential,
            Err(cause) => return Err(reached.failed(declared, cause)),
        };
        if allowance.left().is_none() {
            return Err(reached.failed(declared, FetchFailureCause::Deadline));
        }
        let asked = Asked {
            shallow: Shallow::NoChange,
            transport: allowance.of_each_request(),
            interrupted: &allowance.interrupted,
            credential: &credential,
        };
        let received = tracked
            .forced_refspec(&clone)
            .and_then(|refspec| reached.narrowed_to(&refspec))
            .and_then(|remote| received(remote, asked, progress));
        received.map_err(|error| {
            let cause = match allowance.left() {
                None => FetchFailureCause::Deadline,
                Some(_) if refused_to_follow_a_redirect(&error) => FetchFailureCause::Moved,
                Some(_) => cause_of(error, &credential),
            };
            reached.failed(declared, cause)
        })
    });
    match fetched {
        Ok(()) => FetchOutcome::Fetched,
        Err(failure) => FetchOutcome::Unfetched(failure),
    }
}

pub fn deepen<P>(
    declared: DeclaredClone<'_>,
    credential: impl FnOnce() -> Result<Credential, UnreadToken>,
    progress: P,
) -> Result<(), FetchFailure>
where
    P: NestedProgress,
    P::SubProgress: 'static,
{
    TrackedBranch::of(declared)?;
    let clone = reopened(declared)?;
    let followed =
        remote_of_the_branch_checked_out(&clone).map_err(|error| unopened(declared, error))?;
    let reached = Reached::in_clone(&clone, followed.as_bstr(), declared)?;
    let credential = match credential() {
        Ok(credential) => credential,
        Err(unread) => return Err(reached.failed(declared, unread.into())),
    };
    let asked = Asked {
        shallow: Shallow::undo(),
        transport: waiting_however_long_it_takes(),
        interrupted: &AtomicBool::new(false),
        credential: &credential,
    };
    received(reached.remote.clone(), asked, progress)
        .map_err(|error| reached.failed(declared, cause_of(error, &credential)))
}

fn reopened(declared: DeclaredClone<'_>) -> Result<gix::Repository, FetchFailure> {
    #[expect(
        clippy::disallowed_methods,
        reason = "machine::local::git is the one place the configurator opens a clone to fetch into"
    )]
    gix::open_opts(declared.directory, open::Options::isolated())
        .and_then(|mut clone| {
            clone.committer_or_set_generic_fallback()?;
            Ok(clone)
        })
        .map_err(|error| unopened(declared, error))
}

fn unopened(declared: DeclaredClone<'_>, error: gix::Error) -> FetchFailure {
    FetchFailure {
        clone: declared.directory.to_path_buf(),
        url: declared.repository.url(),
        cause: FetchFailureCause::Gix(GixFailure::from(error)),
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct TrackingUnread(Unreadable);

fn remote_of(clone: &gix::Repository, branch: &BStr) -> BString {
    clone
        .branch_remote_name(branch, Direction::Fetch)
        .map(|remote| remote.as_bstr().to_owned())
        .filter(|remote| remote != THIS_REPOSITORY)
        .unwrap_or_else(|| ORIGIN.into())
}

fn remote_of_the_branch_checked_out(clone: &gix::Repository) -> gix::Result<BString> {
    let branch = clone
        .head_name()?
        .filter(|reference| reference.category() == Some(Category::LocalBranch));
    Ok(match branch {
        Some(branch) => remote_of(clone, branch.shorten()),
        None => ORIGIN.into(),
    })
}

struct Reached<'clone> {
    remote: gix::Remote<'clone>,
    url: String,
}

impl<'clone> Reached<'clone> {
    fn in_clone(
        clone: &'clone gix::Repository,
        followed: &BStr,
        declared: DeclaredClone<'_>,
    ) -> Result<Self, FetchFailure> {
        let failing = |url: String, cause| FetchFailure {
            clone: declared.directory.to_path_buf(),
            url,
            cause,
        };

        let Some(written) = written_url_of(clone, followed) else {
            let unread = format!("the remote {followed}, whose address cannot be read,");
            return Err(failing(unread, FetchFailureCause::OtherAddress));
        };
        let url = without_credentials(&written).to_string();
        if !names(&written, declared.repository) {
            return Err(failing(url, FetchFailureCause::OtherAddress));
        }
        match remote_without_credentials(clone, followed) {
            Ok(remote) => Ok(Self { remote, url }),
            Err(error) => Err(failing(url, FetchFailureCause::Gix(error.into()))),
        }
    }

    fn narrowed_to(&self, refspec: &str) -> gix::Result<gix::Remote<'clone>> {
        let mut remote = self.remote.clone().with_fetch_tags(Tags::None);
        remote.replace_refspecs([BStr::new(refspec)], Direction::Fetch)?;
        Ok(remote)
    }

    fn failed(&self, declared: DeclaredClone<'_>, cause: FetchFailureCause) -> FetchFailure {
        FetchFailure {
            clone: declared.directory.to_path_buf(),
            url: self.url.clone(),
            cause,
        }
    }
}

fn written_url_of(clone: &gix::Repository, remote: &BStr) -> Option<gix::Url> {
    clone
        .try_find_remote_without_url_rewrite(remote)?
        .ok()?
        .url(Direction::Fetch)
        .cloned()
}

fn remote_without_credentials<'clone>(
    clone: &'clone gix::Repository,
    remote: &BStr,
) -> gix::Result<gix::Remote<'clone>> {
    let remote = clone.find_remote(remote)?;
    let bare = remote.url(Direction::Fetch).map(without_credentials);
    match bare {
        Some(bare) => remote.with_url_without_url_rewrite(bare),
        None => Ok(remote),
    }
}

struct Asked<'run> {
    shallow: Shallow,
    transport: http::Options,
    interrupted: &'run AtomicBool,
    credential: &'run Credential,
}

fn received<P>(remote: gix::Remote<'_>, asked: Asked<'_>, mut progress: P) -> gix::Result<()>
where
    P: NestedProgress,
    P::SubProgress: 'static,
{
    let received = remote
        .connect(Direction::Fetch)?
        .with_credentials(asked.credential.answering())
        .with_transport_options(Box::new(asked.transport))
        .prepare_fetch(&mut progress, ref_map::Options::default())?
        .with_shallow(asked.shallow)
        .receive(progress, asked.interrupted)?;
    if let Status::Change {
        write_pack_bundle, ..
    } = received.status
        && let Some(keeping) = write_pack_bundle.keep_path
    {
        let _ = fs::remove_file(keeping);
    }
    Ok(())
}

fn cause_of(error: gix::Error, credential: &Credential) -> FetchFailureCause {
    match error.is_unauthenticated() {
        true => FetchFailureCause::RefusedCredential {
            account: credential.account().cloned(),
        },
        false => FetchFailureCause::Gix(error.into()),
    }
}

fn refused_to_follow_a_redirect(error: &gix::Error) -> bool {
    error
        .iter_errors()
        .filter_map(|cause| cause.downcast_ref::<gix_reqwest::Error>())
        .any(gix_reqwest::Error::is_redirect)
}

impl From<UnreadToken> for FetchFailureCause {
    fn from(UnreadToken { account, refused }: UnreadToken) -> Self {
        FetchFailureCause::UnreadToken {
            account,
            refused: Arc::new(refused),
        }
    }
}

#[cfg(test)]
mod tests;
