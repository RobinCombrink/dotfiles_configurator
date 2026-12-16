use std::path::{Path, PathBuf};

use crate::MemberDirectory;
use crate::directory::{MANIFEST, normalised};
use crate::exclusion::Exclusion;
use crate::files::{Disk, Files};
use crate::refusal::LoadRefusal;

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
                    fault: crate::refusal::Fault::Disk(error),
                }
            })?;
            toml::from_str(&text).map_err(|error| LoadRefusal::ManifestUnparsable {
                manifest: manifest.display().to_string(),
                reason: error.to_string(),
            })
        };

        let named = read(package)?
            .get("package")
            .and_then(|section| section.get("workspace"))
            .and_then(toml::Value::as_str)
            .map(str::to_owned);
        if let Some(named) = named {
            return Ok(Self::at(&normalised(&package.join(named))));
        }
        for ancestor in package.ancestors() {
            if !ancestor.join(MANIFEST).is_file() {
                continue;
            }
            let Some(workspace) = read(ancestor)?
                .get("workspace")
                .and_then(toml::Value::as_table)
                .map(Exclusion::of)
            else {
                continue;
            };
            let excluded = match package.strip_prefix(ancestor) {
                Ok(relative) => MemberDirectory::of_relative(relative)
                    .is_some_and(|relative| workspace.excludes(&relative)),
                Err(_) => false,
            };
            if !excluded {
                return Ok(Self::at(ancestor));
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

    use git_reading::{Tree, TreeId};

    use super::{Readable, Source, sealed};
    use crate::MemberDirectory;
    use crate::files::Listed;
    use crate::refusal::LoadRefusal;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AtCommit {
        pub(crate) subtrees: BTreeMap<MemberDirectory, TreeId>,
    }

    impl sealed::Sealed for AtCommit {}

    impl Source for AtCommit {}

    impl sealed::Sealed for &Tree<'_> {}

    impl<'tree, 'repository> Readable for &'tree Tree<'repository> {
        type Source = AtCommit;
        type Files = Listed<'tree, 'repository>;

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
mod tests;
