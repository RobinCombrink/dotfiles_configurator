use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use cargo_names::{BinaryName, PackageName};
use serde::de::DeserializeOwned;

use crate::MemberDirectory;
use crate::directory::normalised;
use crate::refusal::MetadataUnreadable;

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub(crate) name: PackageName,
    pub(crate) directory: MemberDirectory,
    pub(crate) edition: Edition,
    pub(crate) targets: Vec<Target>,
    pub(crate) dependencies: Vec<Dependency>,
    pub(crate) binding: Binding,
    pub(crate) metadata: Option<toml::Value>,
}

impl Member {
    pub fn name(&self) -> &PackageName {
        &self.name
    }

    pub fn directory(&self) -> &MemberDirectory {
        &self.directory
    }

    pub fn manifest(&self) -> String {
        self.directory.manifest()
    }

    pub fn edition(&self) -> Edition {
        self.edition
    }

    pub fn targets(&self) -> &[Target] {
        &self.targets
    }

    pub fn binaries(&self) -> BTreeSet<BinaryName> {
        self.targets
            .iter()
            .filter_map(|target| match &target.kind {
                TargetKind::Binary(name) => Some(name.clone()),
                TargetKind::Library { .. }
                | TargetKind::Example
                | TargetKind::Test
                | TargetKind::Bench
                | TargetKind::BuildScript => None,
            })
            .collect()
    }

    pub fn dependencies(&self) -> &[Dependency] {
        &self.dependencies
    }

    pub fn binding(&self) -> &Binding {
        &self.binding
    }

    pub fn metadata<M: DeserializeOwned>(&self) -> Result<Option<M>, MetadataUnreadable> {
        let Some(table) = &self.metadata else {
            return Ok(None);
        };
        table
            .clone()
            .try_into()
            .map(Some)
            .map_err(|cause| MetadataUnreadable {
                member: self.name.clone(),
                cause,
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Edition {
    E2015,
    E2018,
    E2021,
    E2024,
}

impl Edition {
    pub(crate) fn named(spelled: &str) -> Option<Self> {
        match spelled {
            "2015" => Some(Self::E2015),
            "2018" => Some(Self::E2018),
            "2021" => Some(Self::E2021),
            "2024" => Some(Self::E2024),
            _ => None,
        }
    }

    pub(crate) fn implied_resolver(self) -> Resolver {
        match self {
            Edition::E2015 | Edition::E2018 => Resolver::V1,
            Edition::E2021 => Resolver::V2,
            Edition::E2024 => Resolver::V3,
        }
    }
}

impl fmt::Display for Edition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Edition::E2015 => "2015",
            Edition::E2018 => "2018",
            Edition::E2021 => "2021",
            Edition::E2024 => "2024",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Target {
    pub(crate) name: String,
    pub(crate) kind: TargetKind,
    pub(crate) source: TargetSource,
}

impl Target {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> &TargetKind {
        &self.kind
    }

    pub fn source(&self) -> &TargetSource {
        &self.source
    }
}

/// Where a target's root file is. Cargo builds a target from a file outside the workspace root as
/// readily as one beneath it, so a path outside is held apart rather than refused.
///
/// ```
/// use std::path::PathBuf;
///
/// use cargo_workspace::{MemberDirectory, TargetSource};
///
/// let gate = MemberDirectory::root().joined("tools/gate").expect("beneath the root");
///
/// assert_eq!(
///     TargetSource::declared_in(&gate, "src/main.rs"),
///     TargetSource::Beneath("tools/gate/src/main.rs".to_owned())
/// );
/// assert_eq!(
///     TargetSource::declared_in(&gate, "../../../shared/lib.rs"),
///     TargetSource::Outside(PathBuf::from("../shared/lib.rs"))
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetSource {
    Beneath(String),
    Outside(PathBuf),
}

impl TargetSource {
    pub fn declared_in(directory: &MemberDirectory, declared: &str) -> Self {
        match directory.joined(declared) {
            Some(beneath) => Self::Beneath(beneath.as_str().to_owned()),
            None => Self::Outside(normalised(
                &Path::new(directory.as_str()).join(declared.replace('\\', "/")),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetKind {
    Library { crate_types: Vec<String> },
    Binary(BinaryName),
    Example,
    Test,
    Bench,
    BuildScript,
}

impl TargetKind {
    pub fn kinds(&self) -> Vec<String> {
        match self {
            TargetKind::Library { crate_types } => crate_types.clone(),
            TargetKind::Binary(_) => vec!["bin".to_owned()],
            TargetKind::Example => vec!["example".to_owned()],
            TargetKind::Test => vec!["test".to_owned()],
            TargetKind::Bench => vec!["bench".to_owned()],
            TargetKind::BuildScript => vec!["custom-build".to_owned()],
        }
    }

    pub fn is_library(&self) -> bool {
        match self {
            TargetKind::Library { .. } => true,
            TargetKind::Binary(_)
            | TargetKind::Example
            | TargetKind::Test
            | TargetKind::Bench
            | TargetKind::BuildScript => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dependency {
    pub(crate) package: PackageName,
    pub(crate) key: String,
    pub(crate) kind: DependencyKind,
    pub(crate) platform: Option<String>,
    pub(crate) path: Option<MemberDirectory>,
}

impl Dependency {
    pub fn package(&self) -> &PackageName {
        &self.package
    }

    pub fn renamed(&self) -> Option<&str> {
        (self.key != self.package.as_str()).then_some(self.key.as_str())
    }

    pub fn imported_as(&self) -> String {
        self.key.replace('-', "_")
    }

    pub fn kind(&self) -> DependencyKind {
        self.kind
    }

    pub fn platform(&self) -> Option<&str> {
        self.platform.as_deref()
    }

    pub fn path(&self) -> Option<&MemberDirectory> {
        self.path.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DependencyKind {
    Normal,
    Development,
    Build,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Resolver {
    V1,
    V2,
    V3,
}

impl Resolver {
    pub(crate) fn named(spelled: &str) -> Option<Self> {
        match spelled {
            "1" => Some(Self::V1),
            "2" => Some(Self::V2),
            "3" => Some(Self::V3),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub(crate) profile: Option<toml::Value>,
    pub(crate) patch: Option<toml::Value>,
    pub(crate) replace: Option<toml::Value>,
    pub(crate) resolver: Resolver,
    pub(crate) inherited: BTreeMap<String, toml::Value>,
}

impl Binding {
    pub fn profile(&self) -> Option<&toml::Value> {
        self.profile.as_ref()
    }

    pub fn patch(&self) -> Option<&toml::Value> {
        self.patch.as_ref()
    }

    pub fn replace(&self) -> Option<&toml::Value> {
        self.replace.as_ref()
    }

    pub fn resolver(&self) -> Resolver {
        self.resolver
    }

    pub fn inherited(&self) -> &BTreeMap<String, toml::Value> {
        &self.inherited
    }
}
