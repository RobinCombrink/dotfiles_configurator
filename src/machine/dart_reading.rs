use {
    crate::{
        configuration::{
            DartPackageName, GitCommit, GitReferenceName, GitRemoteUrl, RepositorySubdirectory,
        },
        machine::{FailedExit, FileReadFailure, ProgramStartFailure},
    },
    git_reading::Unreadable,
    std::{
        collections::BTreeMap,
        error::Error,
        fmt::{Display, Formatter},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub struct DartMirrors {
    cache: PathBuf,
    by_url: BTreeMap<GitRemoteUrl, Vec<PathBuf>>,
    unread: Option<UnreadMirror>,
}

#[derive(Debug, Clone)]
pub struct UnreadMirror {
    pub mirror: PathBuf,
    pub failure: Arc<Unreadable>,
}

impl DartMirrors {
    pub fn of(
        cache: PathBuf,
        copies: impl IntoIterator<Item = (PathBuf, Result<Option<GitRemoteUrl>, Unreadable>)>,
    ) -> Self {
        let mut by_url: BTreeMap<GitRemoteUrl, Vec<PathBuf>> = BTreeMap::new();
        let mut unread = None;
        for (mirror, url) in copies {
            match url {
                Ok(Some(url)) => by_url.entry(url).or_default().push(mirror),
                Ok(None) => {}
                Err(failure) => {
                    unread.get_or_insert(UnreadMirror {
                        mirror,
                        failure: Arc::new(failure),
                    });
                }
            }
        }
        Self {
            cache,
            by_url,
            unread,
        }
    }

    pub fn copy_of(&self, url: &GitRemoteUrl) -> Result<Option<&Path>, DartReadFailure> {
        match (self.by_url.get(url).map(Vec::as_slice), &self.unread) {
            (Some([mirror]), _) => Ok(Some(mirror)),
            (Some([]) | None, Some(unread)) => Err(DartReadFailure::MirrorUnread(unread.clone())),
            (Some([]) | None, None) => Ok(None),
            (Some(several), _) => Err(DartReadFailure::SeveralMirrors {
                count: several.len(),
                url: url.clone(),
                mirrors: self.cache.clone(),
            }),
        }
    }
}

#[derive(Debug, Clone)]
pub enum DartReadFailure {
    FileRead(FileReadFailure),
    ProgramStart(ProgramStartFailure),
    PubspecUnparsed {
        pubspec: PathBuf,
        error: Arc<serde_saphyr::Error>,
    },
    LockUnparsed {
        lock: PathBuf,
        error: Arc<serde_saphyr::Error>,
    },
    LockHoldsNoEntry {
        lock: PathBuf,
        package: DartPackageName,
    },
    SeveralMirrors {
        count: usize,
        url: GitRemoteUrl,
        mirrors: PathBuf,
    },
    MirrorUnread(UnreadMirror),
    OriginUnlisted {
        mirror: PathBuf,
        url: GitRemoteUrl,
        failure: FailedExit,
    },
    OriginUnfetched {
        mirror: PathBuf,
        url: GitRemoteUrl,
        failure: FailedExit,
    },
    OriginAnsweredAnUnreadableCommit {
        reference: GitReferenceName,
        listed: String,
    },
    OriginHoldsNoReference {
        url: GitRemoteUrl,
        reference: GitReferenceName,
    },
    TreeUnread {
        mirror: PathBuf,
        failure: Arc<Unreadable>,
    },
    MirrorHoldsNoDirectory {
        mirror: PathBuf,
        commit: GitCommit,
        path: RepositorySubdirectory,
    },
}

impl From<FileReadFailure> for DartReadFailure {
    fn from(failure: FileReadFailure) -> Self {
        DartReadFailure::FileRead(failure)
    }
}

impl From<ProgramStartFailure> for DartReadFailure {
    fn from(failure: ProgramStartFailure) -> Self {
        DartReadFailure::ProgramStart(failure)
    }
}

const ROUTING_REMEDY: &str =
    "Check that the shared .gitconfig routes the pub cache to an account that can read";

impl Display for DartReadFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            DartReadFailure::FileRead(failure) => Display::fmt(failure, formatter),
            DartReadFailure::ProgramStart(failure) => Display::fmt(failure, formatter),
            DartReadFailure::PubspecUnparsed { pubspec, error } => write!(
                formatter,
                "{} could not be read as a pubspec: {error}",
                pubspec.display()
            ),
            DartReadFailure::LockUnparsed { lock, error } => write!(
                formatter,
                "{} could not be read as a lock file: {error}",
                lock.display()
            ),
            DartReadFailure::LockHoldsNoEntry { lock, package } => {
                write!(formatter, "{} holds no entry for {package}", lock.display())
            }
            DartReadFailure::SeveralMirrors {
                count,
                url,
                mirrors,
            } => write!(
                formatter,
                "{count} copies of {url} sit under {}, so which one pub reads cannot be told",
                mirrors.display()
            ),
            DartReadFailure::MirrorUnread(UnreadMirror { mirror, failure }) => write!(
                formatter,
                "which repository {} is a copy of could not be told: {failure}",
                mirror.display()
            ),
            DartReadFailure::OriginUnlisted {
                mirror,
                url,
                failure,
            } => write!(
                formatter,
                "git ls-remote in {} {failure}. {ROUTING_REMEDY} {url}",
                mirror.display()
            ),
            DartReadFailure::OriginUnfetched {
                mirror,
                url,
                failure,
            } => write!(
                formatter,
                "git fetch in {} {failure}. {ROUTING_REMEDY} {url}",
                mirror.display()
            ),
            DartReadFailure::OriginAnsweredAnUnreadableCommit { reference, listed } => write!(
                formatter,
                "origin answered for {reference} with {listed:?}, which is not a full commit"
            ),
            DartReadFailure::OriginHoldsNoReference { url, reference } => {
                write!(
                    formatter,
                    "origin {url} holds no reference named {reference}"
                )
            }
            DartReadFailure::TreeUnread { mirror, failure } => {
                write!(formatter, "in {}, {failure}", mirror.display())
            }
            DartReadFailure::MirrorHoldsNoDirectory {
                mirror,
                commit,
                path,
            } => write!(
                formatter,
                "{} holds no directory {path} at {commit}",
                mirror.display()
            ),
        }
    }
}

impl Error for DartReadFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            DartReadFailure::FileRead(failure) => failure.source(),
            DartReadFailure::ProgramStart(failure) => failure.source(),
            DartReadFailure::PubspecUnparsed { error, .. }
            | DartReadFailure::LockUnparsed { error, .. } => Some(error.as_ref()),
            DartReadFailure::MirrorUnread(UnreadMirror { failure, .. })
            | DartReadFailure::TreeUnread { failure, .. } => Some(failure.as_ref()),
            DartReadFailure::LockHoldsNoEntry { .. }
            | DartReadFailure::SeveralMirrors { .. }
            | DartReadFailure::OriginUnlisted { .. }
            | DartReadFailure::OriginUnfetched { .. }
            | DartReadFailure::OriginAnsweredAnUnreadableCommit { .. }
            | DartReadFailure::OriginHoldsNoReference { .. }
            | DartReadFailure::MirrorHoldsNoDirectory { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DartLocations {
    pub install_directory: PathBuf,
    pub pub_cache_directory: PathBuf,
}

impl DartLocations {
    /// ```
    /// # use {
    /// #     dotfiles_configurator::{
    /// #         configuration::DartPackageName, machine::dart_reading::DartLocations,
    /// #     },
    /// #     std::path::PathBuf,
    /// # };
    /// let locations = DartLocations {
    ///     install_directory: PathBuf::from("/install"),
    ///     pub_cache_directory: PathBuf::from("/cache"),
    /// };
    ///
    /// assert_eq!(
    ///     locations.bundles_of(&DartPackageName::from("coderabbit_findings")),
    ///     PathBuf::from("/install/app-bundles/coderabbit_findings/git")
    /// );
    /// assert_eq!(locations.mirrors(), PathBuf::from("/cache/git/cache"));
    /// ```
    pub fn bundles_of(&self, name: &DartPackageName) -> PathBuf {
        self.install_directory
            .join("app-bundles")
            .join(name.as_ref())
            .join("git")
    }

    pub fn mirrors(&self) -> PathBuf {
        self.pub_cache_directory.join("git").join("cache")
    }

    pub fn binaries(&self) -> PathBuf {
        self.install_directory.join("bin")
    }

    pub fn shim_of(&self, executable: &str) -> PathBuf {
        self.binaries().join(format!("{executable}{SHIM_SUFFIX}"))
    }
}

#[cfg(target_family = "windows")]
const SHIM_SUFFIX: &str = ".bat";

#[cfg(target_family = "unix")]
const SHIM_SUFFIX: &str = "";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DartReading {
    Current,
    Drifted(DartDrift),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DartDrift {
    NoBundle,
    SeveralBundles(usize),
    InstalledFromElsewhere(OtherSource),
    MissingShims(Vec<String>),
    NoMirror,
    AtAnotherCommit {
        installed: GitCommit,
        desired: GitCommit,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherSource {
    Git {
        url: GitRemoteUrl,
        path: RepositorySubdirectory,
    },
    Hosted,
    Path,
    Sdk,
}

impl Display for OtherSource {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            OtherSource::Git { url, path } => write!(formatter, "{path} in {url}"),
            OtherSource::Hosted => formatter.write_str("a hosted source rather than git"),
            OtherSource::Path => formatter.write_str("a path source rather than git"),
            OtherSource::Sdk => formatter.write_str("an sdk source rather than git"),
        }
    }
}

impl Display for DartDrift {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DartDrift::NoBundle => formatter.write_str("dart has not installed it"),
            DartDrift::SeveralBundles(count) => {
                write!(
                    formatter,
                    "dart holds {count} bundles of it where it keeps one"
                )
            }
            DartDrift::InstalledFromElsewhere(source) => {
                write!(formatter, "installed from {source}")
            }
            DartDrift::MissingShims(executables) => write!(
                formatter,
                "dart's bin directory holds no shim for {}",
                executables.join(", ")
            ),
            DartDrift::NoMirror => {
                formatter.write_str("pub holds no copy of the repository it is installed from")
            }
            DartDrift::AtAnotherCommit { installed, desired } => write!(
                formatter,
                "installed from {installed}, and the declared reference names {desired}"
            ),
        }
    }
}
