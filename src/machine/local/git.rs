use {
    crate::machine::gix_failure::GixFailure,
    configuration::{CloneDepth, RepositoryClone},
    gix::{
        NestedProgress,
        clone::PrepareFetch,
        config::{File, Source},
        create, open,
        protocol::transport::client::blocking_io::http::{self, options::FollowRedirects},
        remote::fetch::{Shallow, Tags},
    },
    std::{
        fs,
        io::{self, ErrorKind},
        path::{Path, PathBuf},
        sync::{Arc, Mutex, atomic::AtomicBool},
        time::Duration,
    },
};

mod configured;

pub use configured::GitConfiguration;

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

#[derive(Debug, Clone, Copy)]
pub struct NewClone<'run> {
    pub url: &'run str,
    pub directory: &'run Path,
    pub history: CloneHistory,
}

pub fn clone<P>(
    new: NewClone<'_>,
    configuration: &GitConfiguration,
    progress: P,
) -> Result<(), CloneFailure>
where
    P: NestedProgress,
    P::SubProgress: 'static,
{
    let before = Before::of(new.directory);
    cloned_into(new, configuration, progress).inspect_err(|_| before.restored(new.directory))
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
    let preparing = preparing
        .with_in_memory_config_overrides(line_endings)
        .with_shallow(Shallow::from(history))
        .configure_connection(|connection| {
            connection.set_transport_options(Box::new(waiting_however_long_it_takes()));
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

    fn restored(&self, clone_directory: &Path) {
        match self {
            Before::Absent { absent_above } => {
                let _ = fs::remove_dir_all(clone_directory);
                for above in absent_above {
                    let _ = fs::remove_dir(above);
                }
            }
            Before::Empty => emptied(clone_directory),
            Before::Holding => {}
        }
    }
}

fn is_absent(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

fn emptied(directory: &Path) {
    let Ok(held) = fs::read_dir(directory) else {
        return;
    };
    for entry in held.flatten() {
        let path = entry.path();
        let _ = match entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            true => fs::remove_dir_all(path),
            false => fs::remove_file(path),
        };
    }
}

#[cfg(test)]
mod tests;
