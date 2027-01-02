#[cfg(test)]
mod tests;

use {
    crate::{
        machine::{
            FailedExit, FileReadFailure, ProgramStartFailure, Tool,
            dart_reading::{
                DartDrift, DartLocations, DartMirrors, DartReadFailure, DartReading, OtherSource,
            },
            invocation::without_terminal_prompts,
            local::{capture_with, git_arguments},
        },
        reporting::RunReport,
    },
    configuration::{
        DartPackage, DartPackageName, DartReference, DartSource, GitCommit, GitReferenceName,
        GitRemoteUrl, RepositorySubdirectory,
    },
    git_names::RemoteName,
    git_reading::{Entry, Repository, TreeId, Unreadable},
    serde::{Deserialize, de::IgnoredAny},
    std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

const LOCK_FILE: &str = "pubspec.lock";
const PEELED_SUFFIX: &str = "^{}";

pub fn mirrors(locations: &DartLocations) -> Result<DartMirrors, FileReadFailure> {
    let cache = locations.mirrors();
    let copies = directories_in(&cache)?.into_iter().map(|mirror| {
        let url = origin_of(&mirror);
        (mirror, url)
    });
    Ok(DartMirrors::of(cache, copies))
}

fn origin_of(mirror: &Path) -> Result<Option<GitRemoteUrl>, Unreadable> {
    let url = Repository::open(mirror)?.remote_url(&RemoteName::origin())?;
    Ok(url.map(GitRemoteUrl::from))
}

#[derive(Debug, Clone)]
pub enum Unanswered {
    NotStarted(ProgramStartFailure),
    Refused(FailedExit),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginReferences(Vec<(String, String)>);

impl OriginReferences {
    pub fn naming<'listed>(
        references: impl IntoIterator<Item = (&'listed str, &'listed str)>,
    ) -> Self {
        Self(
            references
                .into_iter()
                .map(|(reference, object)| (reference.to_owned(), object.to_owned()))
                .collect(),
        )
    }

    fn listed_in(listing: &str) -> Self {
        Self::naming(
            listing
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .map(|(object, reference)| (reference, object)),
        )
    }

    fn object_at(&self, reference: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(listed, _)| listed == reference)
            .map(|(_, object)| object.as_str())
    }

    fn object_named(&self, name: &GitReferenceName) -> Option<&str> {
        references_in_the_order_git_resolves(name)
            .iter()
            .find_map(|reference| {
                self.object_at(&format!("{reference}{PEELED_SUFFIX}"))
                    .or_else(|| self.object_at(reference))
            })
    }
}

pub trait PubMirrors {
    fn listing(
        &self,
        mirror: &Path,
        name: &GitReferenceName,
    ) -> Result<OriginReferences, Unanswered>;

    fn fetch(&self, mirror: &Path, name: &GitReferenceName) -> Result<(), Unanswered>;
}

pub struct MirrorsAskedOfGit<'run> {
    pub report: &'run RunReport,
}

impl PubMirrors for MirrorsAskedOfGit<'_> {
    fn listing(
        &self,
        mirror: &Path,
        name: &GitReferenceName,
    ) -> Result<OriginReferences, Unanswered> {
        // 2026-10-06: `git ls-remote origin v1` listed only `refs/tags/v1` at the annotated tag's
        // own object; naming `v1^{}` beside it added the `refs/tags/v1^{}` line carrying the
        // commit. git 2.52.0 on Windows 11.
        let peeled = format!("{name}{PEELED_SUFFIX}");
        self.git(
            mirror,
            &["ls-remote", "origin", name.as_ref(), peeled.as_str()],
        )
        .map(|listing| OriginReferences::listed_in(&listing))
    }

    fn fetch(&self, mirror: &Path, name: &GitReferenceName) -> Result<(), Unanswered> {
        self.git(mirror, &["fetch", "origin", name.as_ref()])
            .map(|_| ())
    }
}

impl MirrorsAskedOfGit<'_> {
    fn git(&self, mirror: &Path, arguments: &[&str]) -> Result<String, Unanswered> {
        let output = capture_with(
            Path::new(Tool::Git.program()),
            &git_arguments(mirror, arguments),
            &without_terminal_prompts(),
            self.report,
        )
        .map_err(Unanswered::NotStarted)?;
        match output.exited.succeeded() {
            true => Ok(output.standard_output),
            false => Err(Unanswered::Refused(FailedExit::from(&output))),
        }
    }
}

pub fn read(
    locations: &DartLocations,
    package: &DartPackage,
    mirrors: &DartMirrors,
    asked: &impl PubMirrors,
) -> Result<DartReading, DartReadFailure> {
    let DartSource::Git {
        url,
        path,
        reference,
    } = &package.source;

    let bundles = directories_in(&locations.bundles_of(&package.name))?;
    let bundle = match bundles.as_slice() {
        [] => return Ok(DartReading::Drifted(DartDrift::NoBundle)),
        [bundle] => bundle,
        several => {
            return Ok(DartReading::Drifted(DartDrift::SeveralBundles(
                several.len(),
            )));
        }
    };

    let lock_path = bundle.join(LOCK_FILE);
    let lock = BundleLock::read(&lock_path)?;
    let installed = match lock.installed_from(&lock_path, &package.name, url, path)? {
        Installed::FromTheDeclaredSource(commit) => InstalledPackage {
            commit,
            depends_beyond_itself: lock.depends_beyond(&package.name),
        },
        Installed::FromElsewhere(source) => {
            return Ok(DartReading::Drifted(DartDrift::InstalledFromElsewhere(
                source,
            )));
        }
    };

    let missing: Vec<String> = executables_of(bundle)?
        .into_iter()
        .filter(|executable| !locations.shim_of(executable).is_file())
        .collect();
    if !missing.is_empty() {
        return Ok(DartReading::Drifted(DartDrift::MissingShims(missing)));
    }

    let Some(mirror) = mirrors.copy_of(url)? else {
        return Ok(DartReading::Drifted(DartDrift::NoMirror));
    };

    let tracked = match reference {
        DartReference::Exactly(commit) => {
            return Ok(installed.compared_by_commit(commit));
        }
        DartReference::Tracking(name) => name,
    };
    let references = asked
        .listing(mirror, tracked)
        .map_err(|unanswered| match unanswered {
            Unanswered::NotStarted(failure) => DartReadFailure::from(failure),
            Unanswered::Refused(failure) => DartReadFailure::OriginUnlisted {
                mirror: mirror.to_path_buf(),
                url: url.clone(),
                failure,
            },
        })?;
    let desired = commit_listed(&references, tracked, url)?;
    if let Judgement::Settled(reading) = installed.judged_against(&desired) {
        return Ok(reading);
    }

    asked
        .fetch(mirror, tracked)
        .map_err(|unanswered| match unanswered {
            Unanswered::NotStarted(failure) => DartReadFailure::from(failure),
            Unanswered::Refused(failure) => DartReadFailure::OriginUnfetched {
                mirror: mirror.to_path_buf(),
                url: url.clone(),
                failure,
            },
        })?;
    let directories = Directories {
        installed: subtree(mirror, &installed.commit, path)?,
        desired: subtree(mirror, &desired, path)?,
    };
    Ok(installed.compared_by_directory(&directories, &desired))
}

struct Directories {
    installed: TreeId,
    desired: TreeId,
}

#[derive(Debug)]
struct InstalledPackage {
    commit: GitCommit,
    depends_beyond_itself: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Judgement {
    Settled(DartReading),
    LeftToTheDirectory,
}

impl InstalledPackage {
    fn judged_against(&self, desired: &GitCommit) -> Judgement {
        if self.commit == *desired || self.depends_beyond_itself {
            return Judgement::Settled(self.compared_by_commit(desired));
        }
        Judgement::LeftToTheDirectory
    }

    fn compared_by_directory(&self, directories: &Directories, desired: &GitCommit) -> DartReading {
        match directories.installed == directories.desired {
            true => DartReading::Current,
            false => self.compared_by_commit(desired),
        }
    }

    fn compared_by_commit(&self, desired: &GitCommit) -> DartReading {
        match self.commit == *desired {
            true => DartReading::Current,
            false => DartReading::Drifted(DartDrift::AtAnotherCommit {
                installed: self.commit.clone(),
                desired: desired.clone(),
            }),
        }
    }
}

fn directories_in(directory: &Path) -> Result<Vec<PathBuf>, FileReadFailure> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(FileReadFailure::of(directory, error)),
    };

    let mut bundles = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| FileReadFailure::of(directory, error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| FileReadFailure::of(&entry.path(), error))?;
        if file_type.is_dir() {
            bundles.push(entry.path());
        }
    }
    bundles.sort();
    Ok(bundles)
}

const PUBSPEC_FILE: &str = "pubspec.yaml";
const COMPILED_SUFFIX: &str = std::env::consts::EXE_SUFFIX;

#[derive(Debug, Deserialize)]
struct BundlePubspec {
    #[serde(default)]
    executables: Option<BTreeMap<String, Option<String>>>,
}

// 2026-10-07: dhttpd 4.3.0's bundle held its own pubspec.yaml declaring `executables: dhttpd:`
// with no value, and `dart install` wrote the shim `install\bin\dhttpd.bat` for that key and
// compiled `bundle\bin\dhttpd.exe`; `dart install --help` says a package declaring no executables
// section has every `bin/*.dart` entry point installed. Dart 3.11.1 on Windows 11.
fn executables_of(bundle: &Path) -> Result<Vec<String>, DartReadFailure> {
    let path = bundle.join(PUBSPEC_FILE);
    let text = fs::read_to_string(&path).map_err(|error| FileReadFailure::of(&path, error))?;
    let pubspec: BundlePubspec =
        serde_saphyr::from_str(&text).map_err(|error| DartReadFailure::PubspecUnparsed {
            pubspec: path.clone(),
            error: Arc::new(error),
        })?;

    if let Some(declared) = pubspec.executables {
        return Ok(declared.into_keys().collect());
    }

    let compiled = bundle.join("bundle").join("bin");
    let entries = fs::read_dir(&compiled).map_err(|error| FileReadFailure::of(&compiled, error))?;
    let mut executables = Vec::new();
    for entry in entries {
        let name = entry
            .map_err(|error| FileReadFailure::of(&compiled, error))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if let Some(executable) = name.strip_suffix(COMPILED_SUFFIX) {
            executables.push(executable.to_owned());
        }
    }
    executables.sort();
    Ok(executables)
}

#[derive(Debug, Deserialize)]
struct BundleLock {
    packages: BTreeMap<String, LockedSource>,
}

// 2026-12-29: pub's `system_cache.dart` knows the sources git, hosted, path and sdk, and maps any
// other name to an unknown source.
#[derive(Debug, Deserialize)]
#[serde(tag = "source", content = "description", rename_all = "snake_case")]
enum LockedSource {
    Git(LockedGitDescription),
    Hosted(IgnoredAny),
    Path(IgnoredAny),
    Sdk(IgnoredAny),
}

impl LockedSource {
    fn names_code_outside_a_release(&self) -> bool {
        match self {
            LockedSource::Git(_) | LockedSource::Path(_) => true,
            LockedSource::Hosted(_) | LockedSource::Sdk(_) => false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct LockedGitDescription {
    url: GitRemoteUrl,
    path: RepositorySubdirectory,
    #[serde(rename = "resolved-ref")]
    resolved_reference: GitCommit,
}

#[derive(Debug, PartialEq, Eq)]
enum Installed {
    FromTheDeclaredSource(GitCommit),
    FromElsewhere(OtherSource),
}

impl BundleLock {
    fn read(path: &Path) -> Result<Self, DartReadFailure> {
        let text = fs::read_to_string(path).map_err(|error| FileReadFailure::of(path, error))?;
        Self::decoded(path, &text)
    }

    fn decoded(path: &Path, text: &str) -> Result<Self, DartReadFailure> {
        serde_saphyr::from_str(text).map_err(|error| DartReadFailure::LockUnparsed {
            lock: path.to_path_buf(),
            error: Arc::new(error),
        })
    }

    fn installed_from(
        &self,
        lock: &Path,
        name: &DartPackageName,
        url: &GitRemoteUrl,
        path: &RepositorySubdirectory,
    ) -> Result<Installed, DartReadFailure> {
        let Some(source) = self.packages.get(name.as_ref()) else {
            return Err(DartReadFailure::LockHoldsNoEntry {
                lock: lock.to_path_buf(),
                package: name.clone(),
            });
        };
        Ok(match source {
            LockedSource::Git(locked) if locked.url == *url && locked.path == *path => {
                Installed::FromTheDeclaredSource(locked.resolved_reference.clone())
            }
            LockedSource::Git(locked) => Installed::FromElsewhere(OtherSource::Git {
                url: locked.url.clone(),
                path: locked.path.clone(),
            }),
            LockedSource::Hosted(_) => Installed::FromElsewhere(OtherSource::Hosted),
            LockedSource::Path(_) => Installed::FromElsewhere(OtherSource::Path),
            LockedSource::Sdk(_) => Installed::FromElsewhere(OtherSource::Sdk),
        })
    }

    fn depends_beyond(&self, name: &DartPackageName) -> bool {
        self.packages
            .iter()
            .filter(|(listed, _)| listed.as_str() != name.as_ref())
            .any(|(_, source)| source.names_code_outside_a_release())
    }
}

fn commit_listed(
    references: &OriginReferences,
    name: &GitReferenceName,
    url: &GitRemoteUrl,
) -> Result<GitCommit, DartReadFailure> {
    match references.object_named(name) {
        Some(commit) => GitCommit::try_from(commit).map_err(|_| {
            DartReadFailure::OriginAnsweredAnUnreadableCommit {
                reference: name.clone(),
                listed: commit.to_owned(),
            }
        }),
        None => Err(DartReadFailure::OriginHoldsNoReference {
            url: url.clone(),
            reference: name.clone(),
        }),
    }
}

fn references_in_the_order_git_resolves(name: &GitReferenceName) -> [String; 4] {
    [
        name.to_string(),
        format!("refs/{name}"),
        format!("refs/tags/{name}"),
        format!("refs/heads/{name}"),
    ]
}

fn subtree(
    mirror: &Path,
    commit: &GitCommit,
    path: &RepositorySubdirectory,
) -> Result<TreeId, DartReadFailure> {
    let entry = entry_at(mirror, commit, path).map_err(|failure| DartReadFailure::TreeUnread {
        mirror: mirror.to_path_buf(),
        failure: Arc::new(failure),
    })?;
    match entry {
        Some(Entry::Tree(tree)) => Ok(tree),
        Some(Entry::Blob(_) | Entry::ExecutableBlob(_) | Entry::Symlink(_) | Entry::Commit(_))
        | None => Err(DartReadFailure::MirrorHoldsNoDirectory {
            mirror: mirror.to_path_buf(),
            commit: commit.clone(),
            path: path.clone(),
        }),
    }
}

fn entry_at(
    mirror: &Path,
    commit: &GitCommit,
    path: &RepositorySubdirectory,
) -> Result<Option<Entry>, Unreadable> {
    let repository = Repository::open(mirror)?;
    let Some(tree) = repository.tree(commit)? else {
        return Ok(None);
    };
    tree.entry(path.as_ref())
}
