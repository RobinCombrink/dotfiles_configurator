use child_answer::common_directory::CommonDirectory;
use clock::Clock;
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use crate::holder::{
    Holder, Holding, RecordedHolder, record_beside, recorded_at, removed_at, written_at,
};
use crate::{read_if_present, write_atomically};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Store;

/// A stretch of work every worktree of one repository takes in turn, locked through a file of
/// its own in the common git directory. A crate declares each of its sections as a type, so a
/// crate that cannot name a section cannot hold it.
///
/// ```
/// use child_answer::common_directory::git_common_directory;
/// use child_answer::git_environment::git_in;
/// use clock::SystemClock;
/// use persisted_file::{Held, Holder, Lock, Section};
///
/// struct Rebuild;
///
/// impl Section for Rebuild {
///     const FILE: &'static str = "rebuild.lock";
/// }
///
/// fn rebuilt(_guard: &Held<Rebuild>) {}
///
/// let repository = tempfile::tempdir().expect("a temporary directory");
/// git_in(repository.path(), &["init", "--quiet"])
///     .expect("git is on PATH")
///     .required()
///     .expect("a new repository");
/// let common = git_common_directory(repository.path()).expect("its common git directory");
///
/// let held = Lock::<Rebuild>::in_common_directory(&common)
///     .hold(Holder::new(repository.path(), "rebuild", None), &SystemClock)
///     .expect("an uncontended lock");
/// rebuilt(&held);
///
/// assert!(common.as_path().join("rebuild.lock").is_file());
/// assert!(common.as_path().join("rebuild.lock.holder").is_file());
///
/// drop(held);
/// assert!(!common.as_path().join("rebuild.lock.holder").exists());
/// ```
///
/// A held section guards work and updates no store:
///
/// ```compile_fail
/// use persisted_file::{Change, Held, Section};
///
/// struct Rebuild;
///
/// impl Section for Rebuild {
///     const FILE: &'static str = "rebuild.lock";
/// }
///
/// fn updated(held: Held<Rebuild>) {
///     let _ = held.update(std::path::Path::new("roster.json"), |_| {
///         Ok::<_, ()>(Change::Leave(()))
///     });
/// }
/// ```
///
/// and a held store guards no section:
///
/// ```compile_fail
/// use persisted_file::{Held, Lock, Section};
///
/// struct Rebuild;
///
/// impl Section for Rebuild {
///     const FILE: &'static str = "rebuild.lock";
/// }
///
/// fn rebuilt(_guard: &Held<Rebuild>) {}
///
/// let roster = std::path::Path::new("roster.json");
/// rebuilt(&Lock::beside(roster).hold().expect("an uncontended lock"));
/// ```
pub trait Section {
    const FILE: &'static str;
}

/// An OS lock on a lock file, not yet held. Taking it consumes it, so a lock is held at most
/// once, and a store's file is updated only through the [`Held`] that taking it returns.
///
/// ```
/// use persisted_file::{Change, Lock};
///
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let roster = directory.path().join("roster.json");
///
/// let written = Lock::beside(&roster)
///     .hold()
///     .expect("an uncontended lock")
///     .update(&roster, |held| {
///         assert_eq!(held, None);
///         Ok::<_, std::convert::Infallible>(Change::Write("{}".to_owned(), "written"))
///     })
///     .expect("an update");
///
/// assert_eq!(written, "written");
/// assert_eq!(std::fs::read_to_string(&roster).expect("the roster"), "{}");
/// assert!(directory.path().join("roster.json.lock").is_file());
/// ```
///
/// One hold is one update:
///
/// ```compile_fail
/// use persisted_file::{Change, Lock};
///
/// let roster = std::path::Path::new("roster.json");
/// let held = Lock::beside(roster).hold().expect("an uncontended lock");
/// let _ = held.update(roster, |_| Ok::<_, ()>(Change::Leave(())));
/// let _ = held.update(roster, |_| Ok::<_, ()>(Change::Leave(())));
/// ```
#[derive(Debug)]
pub struct Lock<Purpose> {
    path: PathBuf,
    purpose: PhantomData<Purpose>,
}

impl Lock<Store> {
    pub fn beside(path: &Path) -> Self {
        Self {
            path: path.with_added_extension("lock"),
            purpose: PhantomData,
        }
    }

    pub fn hold(self) -> Result<Held<Store>, Unacquirable> {
        self.locked().map(Held::unrecorded)
    }

    pub fn try_hold(self) -> Result<Tried<Store>, Unacquirable> {
        self.tried_recording(
            (),
            || RecordedHolder::Unrecorded,
            |file, ()| Held::unrecorded(file),
        )
    }
}

impl<S: Section> Lock<S> {
    pub fn in_common_directory(common: &CommonDirectory) -> Self {
        Self {
            path: common.as_path().join(S::FILE),
            purpose: PhantomData,
        }
    }

    pub fn hold(self, holder: Holder, clock: &impl Clock) -> Result<Held<S>, Unacquirable> {
        let record = record_beside(&self.path);
        let file = self.locked()?;
        Ok(held_beside(record, holder, file, clock))
    }

    pub fn try_hold(self, holder: Holder, clock: &impl Clock) -> Result<Tried<S>, Unacquirable> {
        let record = record_beside(&self.path);
        let contended_record = record.clone();
        self.tried_recording(
            holder,
            || recorded_at(&contended_record),
            |file, holder| held_beside(record, holder, file, clock),
        )
    }
}

pub trait Recorded {
    type Recording: fmt::Debug;
}

impl Recorded for Store {
    type Recording = ();
}

impl<S: Section> Recorded for S {
    type Recording = Holder;
}

fn held_beside<S: Section>(
    record: PathBuf,
    holder: Holder,
    locked: File,
    clock: &impl Clock,
) -> Held<S> {
    written_at(&record, &Holding::new(holder, clock.now().into()));
    Held {
        record: Some(record),
        locked,
        purpose: PhantomData,
    }
}

impl<Purpose> Lock<Purpose> {
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn locked(self) -> Result<File, Unacquirable> {
        let file = self.opened()?;
        if let Err(cause) = file.lock() {
            return Err(Unacquirable {
                path: self.path,
                cause,
            });
        }
        Ok(file)
    }

    fn tried_recording(
        self,
        recording: Purpose::Recording,
        held_by: impl FnOnce() -> RecordedHolder,
        held: impl FnOnce(File, Purpose::Recording) -> Held<Purpose>,
    ) -> Result<Tried<Purpose>, Unacquirable>
    where
        Purpose: Recorded,
    {
        let file = self.opened()?;
        match file.try_lock() {
            Ok(()) => Ok(Tried::Held(held(file, recording))),
            Err(TryLockError::WouldBlock) => Ok(Tried::Contended(Contended {
                held_by: held_by(),
                path: self.path,
                file,
                recording,
                purpose: PhantomData,
            })),
            Err(TryLockError::Error(cause)) => Err(Unacquirable {
                path: self.path,
                cause,
            }),
        }
    }

    fn opened(&self) -> Result<File, Unacquirable> {
        let unacquirable = |cause| Unacquirable {
            path: self.path.clone(),
            cause,
        };
        if let Some(directory) = self.path.parent() {
            std::fs::create_dir_all(directory).map_err(unacquirable)?;
        }
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&self.path)
            .map_err(unacquirable)
    }
}

#[derive(Debug)]
pub enum Tried<Purpose: Recorded> {
    Held(Held<Purpose>),
    Contended(Contended<Purpose>),
}

#[derive(Debug)]
#[must_use = "a contended lock is held only once it has been waited for"]
pub struct Contended<Purpose: Recorded> {
    path: PathBuf,
    file: File,
    recording: Purpose::Recording,
    held_by: RecordedHolder,
    purpose: PhantomData<Purpose>,
}

impl Contended<Store> {
    pub fn wait(self) -> Result<Held<Store>, Unacquirable> {
        let (file, ()) = self.locked()?;
        Ok(Held::unrecorded(file))
    }
}

impl<S: Section> Contended<S> {
    pub fn holder(&self) -> &RecordedHolder {
        &self.held_by
    }

    pub fn wait(self, clock: &impl Clock) -> Result<Held<S>, Unacquirable> {
        let record = record_beside(&self.path);
        let (file, holder) = self.locked()?;
        Ok(held_beside(record, holder, file, clock))
    }

    pub fn wait_admitted(
        self,
        admitted: impl FnOnce() -> bool,
        clock: &impl Clock,
    ) -> Result<Option<Held<S>>, Unacquirable> {
        let record = record_beside(&self.path);
        let (file, holder) = self.locked()?;
        Ok(admitted().then(|| held_beside(record, holder, file, clock)))
    }
}

impl<Purpose: Recorded> Contended<Purpose> {
    fn locked(self) -> Result<(File, Purpose::Recording), Unacquirable> {
        if let Err(cause) = self.file.lock() {
            return Err(Unacquirable {
                path: self.path,
                cause,
            });
        }
        Ok((self.file, self.recording))
    }
}

#[derive(Debug)]
pub struct Held<Purpose> {
    record: Option<PathBuf>,
    #[expect(
        dead_code,
        reason = "the lock is held for exactly as long as this file stays open"
    )]
    locked: File,
    purpose: PhantomData<Purpose>,
}

impl<Purpose> Held<Purpose> {
    fn unrecorded(locked: File) -> Self {
        Held {
            record: None,
            locked,
            purpose: PhantomData,
        }
    }
}

impl<Purpose> Drop for Held<Purpose> {
    fn drop(&mut self) {
        if let Some(record) = &self.record {
            removed_at(record);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change<T> {
    Write(String, T),
    Leave(T),
}

#[derive(Debug)]
pub enum UpdateRefused<E> {
    Unreadable { path: PathBuf, cause: io::Error },
    Refused(E),
    Unwritten { path: PathBuf, cause: io::Error },
}

impl Held<Store> {
    pub fn update<T, E>(
        self,
        file: &Path,
        transform: impl FnOnce(Option<&str>) -> Result<Change<T>, E>,
    ) -> Result<T, UpdateRefused<E>> {
        let held = read_if_present(file).map_err(|cause| UpdateRefused::Unreadable {
            path: file.to_path_buf(),
            cause,
        })?;
        let change = transform(held.as_deref()).map_err(UpdateRefused::Refused)?;
        match change {
            Change::Leave(value) => Ok(value),
            Change::Write(text, value) => {
                write_atomically(file, text)
                    .map(|()| value)
                    .map_err(|cause| UpdateRefused::Unwritten {
                        path: file.to_path_buf(),
                        cause,
                    })
            }
        }
    }

    pub fn remove(self, file: &Path) -> io::Result<()> {
        match std::fs::remove_file(file) {
            Err(absent) if absent.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed,
        }
    }
}

#[derive(Debug)]
pub struct Unacquirable {
    pub path: PathBuf,
    pub cause: io::Error,
}

impl fmt::Display for Unacquirable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}: {}", self.path.display(), self.cause)
    }
}

impl std::error::Error for Unacquirable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

impl From<Unacquirable> for io::Error {
    fn from(unacquirable: Unacquirable) -> Self {
        io::Error::new(unacquirable.cause.kind(), unacquirable.to_string())
    }
}

#[cfg(test)]
mod tests;
