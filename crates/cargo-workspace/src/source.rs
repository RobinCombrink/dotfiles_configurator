use std::path::{Path, PathBuf};

use crate::MemberDirectory;
use crate::directory::{MANIFEST, normalised};
use crate::exclusion::{Placement, placement};
use crate::files::{Disk, Files};
use crate::refusal::{Fault, LoadRefusal};

mod sealed {
    pub trait Sealed {}
}

pub trait Source: sealed::Sealed {}

pub trait Readable: sealed::Sealed {
    type Source: Source;
    type Files: Files;

    fn opened(self) -> Result<Self::Files, LoadRefusal>;

    fn source(files: Self::Files) -> Self::Source;
}

/// A workspace as cargo reads it from disk, untracked directories included.
///
/// ```
/// use cargo_workspace::{Workspace, WorkingTree};
///
/// let root = tempfile::tempdir().expect("a directory");
/// std::fs::create_dir_all(root.path().join("src")).expect("src");
/// std::fs::write(root.path().join("src/main.rs"), "fn main() {}").expect("main.rs");
/// std::fs::write(
///     root.path().join("Cargo.toml"),
///     "[package]\nname = \"gate\"\nedition = \"2024\"\n",
/// )
/// .expect("a manifest");
///
/// let workspace = Workspace::load(WorkingTree::at(root.path())).expect("it loads");
///
/// assert_eq!(workspace.members().count(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingTree {
    root: PathBuf,
}

impl WorkingTree {
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    pub fn containing(directory: &Path) -> Result<Self, LoadRefusal> {
        let absolute =
            std::path::absolute(directory).map_err(|error| LoadRefusal::ManifestUnreadable {
                manifest: directory.join(MANIFEST).display().to_string(),
                fault: Fault::Disk(error),
            })?;
        let directory = &normalised(&absolute);
        let no_root = || LoadRefusal::NoWorkspaceRoot {
            directory: directory.to_path_buf(),
        };
        let package = directory
            .ancestors()
            .find(|ancestor| ancestor.join(MANIFEST).is_file())
            .ok_or_else(no_root)?;
        let read = |at: &Path| -> Result<toml::Table, LoadRefusal> {
            let manifest = at.join(MANIFEST);
            let text = std::fs::read_to_string(&manifest).map_err(|error| {
                LoadRefusal::ManifestUnreadable {
                    manifest: manifest.display().to_string(),
                    fault: Fault::Disk(error),
                }
            })?;
            toml::from_str(&text).map_err(|error| LoadRefusal::ManifestUnparsable {
                manifest: manifest.display().to_string(),
                reason: error.to_string(),
            })
        };

        for ancestor in package.ancestors() {
            let manifest = ancestor.join(MANIFEST);
            if !manifest.is_file() {
                continue;
            }
            let relative = || {
                match package.strip_prefix(ancestor) {
                    Ok(relative) => MemberDirectory::of_relative(relative),
                    Err(_) => None,
                }
                .ok_or_else(|| LoadRefusal::ManifestUnreadable {
                    manifest: package.join(MANIFEST).display().to_string(),
                    fault: Fault::NotUtf8,
                })
            };
            let placed = placement(&read(ancestor)?, relative, &manifest.display().to_string())?;
            match placed {
                Placement::Holds => return Ok(Self::at(ancestor)),
                Placement::PassesOver => {}
            }
        }
        Ok(Self::at(package))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl sealed::Sealed for WorkingTree {}

impl Source for WorkingTree {}

impl Readable for WorkingTree {
    type Source = WorkingTree;
    type Files = Disk;

    fn opened(self) -> Result<Disk, LoadRefusal> {
        Ok(Disk::under(&self.root))
    }

    fn source(files: Disk) -> WorkingTree {
        WorkingTree::at(files.root())
    }
}

#[cfg(feature = "at-commit")]
pub use at_commit::AtCommit;

#[cfg(feature = "at-commit")]
mod at_commit {
    use std::collections::BTreeMap;

    use git_reading::TreeId;

    use super::{Readable, Source, sealed};
    use crate::MemberDirectory;
    use crate::files::{CommitFiles, Listed};
    use crate::refusal::LoadRefusal;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AtCommit {
        pub(crate) subtrees: BTreeMap<MemberDirectory, TreeId>,
    }

    impl sealed::Sealed for AtCommit {}

    impl Source for AtCommit {}

    impl<Committed: CommitFiles> sealed::Sealed for &Committed {}

    impl<'commit, Committed: CommitFiles> Readable for &'commit Committed {
        type Source = AtCommit;
        type Files = Listed<'commit, Committed>;

        fn opened(self) -> Result<Self::Files, LoadRefusal> {
            Listed::of(self).map_err(|fault| LoadRefusal::ManifestUnreadable {
                manifest: MemberDirectory::root().manifest(),
                fault,
            })
        }

        fn source(files: Self::Files) -> AtCommit {
            AtCommit {
                subtrees: files.subtrees(),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
