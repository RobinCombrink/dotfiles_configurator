#[cfg(test)]
mod tests;

use {
    crate::{
        configuration::{
            DartPackage, DartPackageName, DartReference, DartSource, GitCommit, GitReferenceName,
            GitRemoteUrl, RepositorySubdirectory,
        },
        machine::{
            CommandOutput, Exited, FailedExit, FileReadFailure, ProgramStartFailure,
            dart_reading::{DartDrift, DartLocations, DartReadFailure, DartReading},
        },
    },
    serde::{Deserialize, de::IgnoredAny},
    std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

const LOCK_FILE: &str = "pubspec.lock";
const GIT_SOURCE: &str = "git";
const PATH_SOURCE: &str = "path";
const PEELED_SUFFIX: &str = "^{}";
// 2026-12-30: `git config --get remote.origin.url` exits 1 in a repository naming no such remote,
// and 128 with "fatal: bad config line 2 in file ./config" in one whose configuration cannot be
// parsed. git 2.56.1 on Windows 11.
const GIT_CONFIG_HOLDS_NO_SUCH_KEY: i32 = 1;

pub fn read(
    locations: &DartLocations,
    package: &DartPackage,
    git: &impl Fn(&Path, &[&str]) -> Result<CommandOutput, ProgramStartFailure>,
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

    let Some(mirror) = mirror_of(&locations.mirrors(), url, git)? else {
        return Ok(DartReading::Drifted(DartDrift::NoMirror));
    };

    let tracked = match reference {
        DartReference::Exactly(commit) => {
            return Ok(installed.compared_by_commit(commit));
        }
        DartReference::Tracking(name) => name,
    };
    let desired = commit_origin_names(&mirror, tracked, url, git)?;
    if let Judgement::Settled(reading) = installed.judged_against(&desired) {
        return Ok(reading);
    }

    fetch(&mirror, tracked, url, git)?;
    let installed_tree = subtree(&mirror, &installed.commit, path, git)?;
    let desired_tree = subtree(&mirror, &desired, path, git)?;
    match installed_tree == desired_tree {
        true => Ok(DartReading::Current),
        false => Ok(installed.compared_by_commit(&desired)),
    }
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
    packages: BTreeMap<String, LockedPackage>,
}

#[derive(Debug, Deserialize)]
struct LockedPackage {
    source: String,
    description: LockedDescription,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum LockedDescription {
    Git(LockedGitDescription),
    Other(IgnoredAny),
}

#[derive(Debug, Deserialize)]
struct LockedGitDescription {
    url: String,
    path: String,
    #[serde(rename = "resolved-ref")]
    resolved_reference: String,
}

enum Installed {
    FromTheDeclaredSource(GitCommit),
    FromElsewhere(String),
}

impl BundleLock {
    fn read(path: &Path) -> Result<Self, DartReadFailure> {
        let text = fs::read_to_string(path).map_err(|error| FileReadFailure::of(path, error))?;
        serde_saphyr::from_str(&text).map_err(|error| DartReadFailure::LockUnparsed {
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
        let Some(entry) = self.packages.get(name.as_ref()) else {
            return Err(DartReadFailure::LockHoldsNoEntry {
                lock: lock.to_path_buf(),
                package: name.clone(),
            });
        };
        let (LockedDescription::Git(description), GIT_SOURCE) =
            (&entry.description, entry.source.as_str())
        else {
            return Ok(Installed::FromElsewhere(format!(
                "a {} source rather than git",
                entry.source
            )));
        };
        if description.url != url.as_ref() || description.path != path.as_ref() {
            return Ok(Installed::FromElsewhere(format!(
                "{} in {}",
                description.path, description.url
            )));
        }

        GitCommit::try_from(description.resolved_reference.as_str())
            .map(Installed::FromTheDeclaredSource)
            .map_err(|_| DartReadFailure::LockNamesAnUnreadableCommit {
                lock: lock.to_path_buf(),
                listed: description.resolved_reference.clone(),
            })
    }

    fn depends_beyond(&self, name: &DartPackageName) -> bool {
        self.packages
            .iter()
            .filter(|(listed, _)| listed.as_str() != name.as_ref())
            .any(|(_, package)| package.source == GIT_SOURCE || package.source == PATH_SOURCE)
    }
}

fn mirror_of(
    mirrors: &Path,
    url: &GitRemoteUrl,
    git: &impl Fn(&Path, &[&str]) -> Result<CommandOutput, ProgramStartFailure>,
) -> Result<Option<PathBuf>, DartReadFailure> {
    let mut matching = Vec::new();
    let mut unread = None;
    for candidate in directories_in(mirrors)? {
        let output = git(&candidate, &["config", "--get", "remote.origin.url"])?;
        match output.exited {
            Exited::Code(0) if output.standard_output.trim() == url.as_ref() => {
                matching.push(candidate);
            }
            Exited::Code(0 | GIT_CONFIG_HOLDS_NO_SUCH_KEY) => {}
            Exited::Code(_) | Exited::WithoutCode => {
                unread.get_or_insert(DartReadFailure::MirrorUnread {
                    mirror: candidate,
                    failure: FailedExit::from(&output),
                });
            }
        }
    }

    match (matching.len(), unread) {
        (0, Some(unread)) => Err(unread),
        (0 | 1, _) => Ok(matching.pop()),
        (several, _) => Err(DartReadFailure::SeveralMirrors {
            count: several,
            url: url.clone(),
            mirrors: mirrors.to_path_buf(),
        }),
    }
}

fn commit_origin_names(
    mirror: &Path,
    name: &GitReferenceName,
    url: &GitRemoteUrl,
    git: &impl Fn(&Path, &[&str]) -> Result<CommandOutput, ProgramStartFailure>,
) -> Result<GitCommit, DartReadFailure> {
    // 2026-10-06: `git ls-remote origin v1` listed only `refs/tags/v1` at the annotated tag's own
    // object; naming `v1^{}` beside it added the `refs/tags/v1^{}` line carrying the commit. git
    // 2.52.0 on Windows 11.
    let peeled = format!("{name}{PEELED_SUFFIX}");
    let output = git(
        mirror,
        &["ls-remote", "origin", name.as_ref(), peeled.as_str()],
    )?;
    if !output.exited.succeeded() {
        return Err(DartReadFailure::OriginUnlisted {
            mirror: mirror.to_path_buf(),
            url: url.clone(),
            failure: FailedExit::from(&output),
        });
    }

    commit_listed(&output.standard_output, name, url)
}

fn commit_listed(
    listing: &str,
    name: &GitReferenceName,
    url: &GitRemoteUrl,
) -> Result<GitCommit, DartReadFailure> {
    let listed: Vec<(&str, &str)> = listing
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    let commit_of = |wanted: &str| {
        listed
            .iter()
            .find(|(_, reference)| *reference == wanted)
            .map(|(commit, _)| *commit)
    };
    let commit = references_in_the_order_git_resolves(name)
        .iter()
        .find_map(|reference| {
            commit_of(&format!("{reference}{PEELED_SUFFIX}")).or_else(|| commit_of(reference))
        });

    match commit {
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

fn fetch(
    mirror: &Path,
    name: &GitReferenceName,
    url: &GitRemoteUrl,
    git: &impl Fn(&Path, &[&str]) -> Result<CommandOutput, ProgramStartFailure>,
) -> Result<(), DartReadFailure> {
    let output = git(mirror, &["fetch", "origin", name.as_ref()])?;
    match output.exited.succeeded() {
        true => Ok(()),
        false => Err(DartReadFailure::OriginUnfetched {
            mirror: mirror.to_path_buf(),
            url: url.clone(),
            failure: FailedExit::from(&output),
        }),
    }
}

fn subtree(
    mirror: &Path,
    commit: &GitCommit,
    path: &RepositorySubdirectory,
    git: &impl Fn(&Path, &[&str]) -> Result<CommandOutput, ProgramStartFailure>,
) -> Result<String, DartReadFailure> {
    let object = format!("{commit}:{path}");
    let output = git(mirror, &["rev-parse", object.as_str()])?;
    match output.exited.succeeded() {
        true => Ok(output.standard_output.trim().to_owned()),
        false => Err(DartReadFailure::TreeUnnamed {
            mirror: mirror.to_path_buf(),
            commit: commit.clone(),
            path: path.clone(),
            failure: FailedExit::from(&output),
        }),
    }
}
