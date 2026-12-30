use {
    crate::configuration::{BinaryName, CrateName},
    cargo_names::PackageName,
    serde::Deserialize,
    std::{
        collections::{BTreeMap, BTreeSet},
        error::Error,
        fmt::{Display, Formatter},
        path::{Path, PathBuf},
        string::FromUtf8Error,
        sync::Arc,
    },
    workspace_lock::{LockRefusal, ManifestRefusal, PathClosureRefusal},
    workspace_members::MembersRefusal,
};

#[cfg(test)]
mod tests;

macro_rules! object_identifier {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(transparent)]
        pub struct $name(String);

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

object_identifier!(Revision);
object_identifier!(ObjectHash);

impl Revision {
    // 2026-09-14: cargo reuses a build it finds in a shared target directory even when the
    // revision asked for differs, installing the previous revision's binary and reporting
    // success, because it fingerprints a git source by its relative path (rust-lang/cargo#13259,
    // open and S-accepted; the fix, PR #13689, was closed unmerged on 2026-05-31). Naming the
    // directory for the revision is what makes that reuse unreachable for a `--git` install, the
    // one build that has a git source and so the one this directory is for.
    pub fn build_directory_in(&self, build_cache: &Path) -> PathBuf {
        build_cache.join(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub crate_subtree: ObjectHash,
    pub workspace_bindings: BTreeMap<String, ObjectHash>,
    pub lock_closure: ObjectHash,
    pub dependency_subtrees: BTreeMap<String, ObjectHash>,
}

impl Fingerprint {
    pub fn difference_from(&self, other: &Self) -> Option<FingerprintDifference> {
        let crate_differs = self.crate_subtree != other.crate_subtree;
        let dependencies_differ = self.workspace_bindings != other.workspace_bindings
            || self.lock_closure != other.lock_closure
            || self.dependency_subtrees != other.dependency_subtrees;

        match (crate_differs, dependencies_differ) {
            (false, false) => None,
            (true, false) => Some(FingerprintDifference::Content),
            (false, true) => Some(FingerprintDifference::Dependencies),
            (true, true) => Some(FingerprintDifference::ContentAndDependencies),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FingerprintDifference {
    Content,
    Dependencies,
    ContentAndDependencies,
}

impl Display for FingerprintDifference {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            FingerprintDifference::Content => "the workspace holds different content for it",
            FingerprintDifference::Dependencies => "its dependencies have changed",
            FingerprintDifference::ContentAndDependencies => {
                "the workspace holds different content for it, and its dependencies have changed"
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberReading {
    pub directory: PathBuf,
    pub desired: Fingerprint,
    pub binaries: BTreeSet<BinaryName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceReading {
    pub revision: Revision,
    pub members: BTreeMap<CrateName, MemberReading>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InferableBinary {
    pub path: String,
    pub name: BinaryName,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemberTree {
    pub holds_a_main_file: bool,
    pub inferable_binaries: Vec<InferableBinary>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DeclaredBinary {
    name: BinaryName,
    path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberManifest {
    pub name: CrateName,
    main_binary: BinaryName,
    declared_binaries: Vec<DeclaredBinary>,
}

impl MemberManifest {
    pub fn binaries(&self, tree: &MemberTree) -> BTreeSet<BinaryName> {
        let main_file = self.main_file_binary(tree);
        let inferable = main_file
            .iter()
            .chain(&tree.inferable_binaries)
            .filter(|candidate| !self.already_declares(candidate))
            .map(|candidate| candidate.name.clone());

        self.declared_binaries
            .iter()
            .map(|declared| declared.name.clone())
            .chain(inferable)
            .collect()
    }

    fn main_file_binary(&self, tree: &MemberTree) -> Option<InferableBinary> {
        tree.holds_a_main_file.then(|| InferableBinary {
            path: "src/main.rs".to_owned(),
            name: self.main_binary.clone(),
        })
    }

    fn already_declares(&self, candidate: &InferableBinary) -> bool {
        self.declared_binaries.iter().any(|declared| {
            declared.name == candidate.name || declared.path.as_deref() == Some(&candidate.path)
        })
    }
}

#[derive(Deserialize)]
struct MemberDocument {
    package: Option<PackageSection>,
    #[serde(default, rename = "bin")]
    binaries: Vec<BinarySection>,
}

#[derive(Deserialize)]
struct BinarySection {
    name: BinaryName,
    path: Option<String>,
}

#[derive(Deserialize)]
struct PackageSection {
    name: PackageName,
}

pub fn read_member_manifest(manifest: &str) -> Result<MemberManifest, MemberManifestRefusal> {
    let document: MemberDocument = toml::from_str(manifest)
        .map_err(|error| MemberManifestRefusal::Unparsable(Arc::new(error)))?;

    let Some(package) = document.package else {
        return Err(MemberManifestRefusal::DeclaresNoPackage);
    };

    Ok(MemberManifest {
        name: CrateName::from(package.name.as_str()),
        main_binary: BinaryName::from(&package.name),
        declared_binaries: document
            .binaries
            .into_iter()
            .map(|section| DeclaredBinary {
                name: section.name,
                path: section.path,
            })
            .collect(),
    })
}

#[derive(Debug, Clone)]
pub enum MemberManifestRefusal {
    Unparsable(Arc<toml::de::Error>),
    DeclaresNoPackage,
}

impl Display for MemberManifestRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            MemberManifestRefusal::Unparsable(error) => Display::fmt(error, formatter),
            MemberManifestRefusal::DeclaresNoPackage => {
                formatter.write_str("it declares no [package]")
            }
        }
    }
}

impl Error for MemberManifestRefusal {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            MemberManifestRefusal::Unparsable(error) => Some(error.as_ref()),
            MemberManifestRefusal::DeclaresNoPackage => None,
        }
    }
}

#[derive(Debug)]
pub enum CrateListingFailure {
    Unread(git2::Error),
    NotNamedInUtf8 { parent: PathBuf },
}

impl Display for CrateListingFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            CrateListingFailure::Unread(error) => Display::fmt(error, formatter),
            CrateListingFailure::NotNamedInUtf8 { parent } => write!(
                formatter,
                "a directory under \"{}\" holding a Cargo.toml is not named in UTF-8",
                parent.display()
            ),
        }
    }
}

impl Error for CrateListingFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            CrateListingFailure::Unread(error) => Some(error),
            CrateListingFailure::NotNamedInUtf8 { .. } => None,
        }
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum WorkspaceReadFailure {
    #[error("the repository at {clone} could not be opened: {error}")]
    CloneUnopened {
        clone: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("the HEAD of the clone at {clone} could not be read: {error}")]
    HeadUnreadable {
        clone: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("the revision checked out in the clone at {clone} is not a branch")]
    NotABranch { clone: PathBuf },
    #[error("{branch} is not a local branch of the clone at {clone}: {error}")]
    NoLocalBranch {
        clone: PathBuf,
        branch: String,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("the branch {branch} of the clone at {clone} tracks no remote branch: {error}")]
    TracksNoRemoteBranch {
        clone: PathBuf,
        branch: String,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("what {branch} tracks in the clone at {clone} does not name a commit: {error}")]
    TrackedNamesNoCommit {
        clone: PathBuf,
        branch: String,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("{revision} is not in this clone: {error}")]
    RevisionNotInClone {
        revision: Revision,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("the tree of {revision} could not be read: {error}")]
    TreeUnreadable {
        revision: Revision,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("it holds no {path}: {error}")]
    FileAbsent {
        path: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("{path} is not a file: {error}")]
    NotAFile {
        path: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("{path} is not text: {error}")]
    NotText {
        path: PathBuf,
        #[source]
        error: Arc<FromUtf8Error>,
    },
    #[error("{0}")]
    LockRefused(#[source] Arc<LockRefusal>),
    #[error("{0}")]
    MembersRefused(#[source] Arc<MembersRefusal<CrateListingFailure>>),
    #[error("its [workspace] member \"{member}\" is not in the repository at {revision}")]
    MemberMissing { member: PathBuf, revision: Revision },
    #[error("\"{directory}\" could not be read against its workspace manifest: {error}")]
    BindingRefused {
        directory: PathBuf,
        #[source]
        error: Arc<ManifestRefusal>,
    },
    #[error("the Cargo.toml of \"{member}\" could not be read: {refusal}")]
    MemberManifestRefused {
        member: PathBuf,
        #[source]
        refusal: MemberManifestRefusal,
    },
    #[error("the path dependencies of \"{member}\" could not be walked: {error}")]
    PathDependenciesRefused {
        member: PathBuf,
        #[source]
        error: Arc<PathClosureRefusal>,
    },
    #[error("\"{directory}\", which \"{member}\" depends on, is not in the repository")]
    DependencyMissing { directory: PathBuf, member: PathBuf },
    #[error("{directory} could not be read: {error}")]
    BinariesUnreadable {
        directory: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("{directory} is not a directory: {error}")]
    BinariesNotADirectory {
        directory: PathBuf,
        #[source]
        error: Arc<git2::Error>,
    },
    #[error("its content could not be hashed: {0}")]
    ContentUnhashed(#[source] Arc<git2::Error>),
}
