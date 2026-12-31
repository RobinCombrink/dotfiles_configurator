use std::fmt;
use std::path::PathBuf;

use cargo_names::PackageName;

use crate::MemberDirectory;
use crate::member::EDITION;

#[derive(Debug, thiserror::Error)]
pub enum LoadRefusal {
    #[error("{manifest} does not parse: {reason}")]
    ManifestUnparsable { manifest: String, reason: String },
    #[error("{manifest} could not be read: {fault}")]
    ManifestUnreadable {
        manifest: String,
        #[source]
        fault: Fault,
    },
    #[error(
        "{manifest} {}, where the one edition supported is {EDITION}",
        stating(.stated)
    )]
    EditionUnsupported {
        manifest: String,
        stated: Option<String>,
    },
    #[error("{manifest} uses {layout}, a layout the model does not support")]
    LayoutUnsupported {
        manifest: String,
        layout: UnsupportedLayout,
    },
    #[error("{manifest}, the member {member}, inherits {key}, which its workspace does not hold")]
    InheritsUnheld {
        manifest: String,
        member: PackageName,
        key: String,
    },
    #[error("{manifest} depends on {dependency} at {directory}, which holds no Cargo.toml")]
    DependencyMissing {
        manifest: String,
        dependency: String,
        directory: MemberDirectory,
    },
    #[error("{manifest} names the path {path:?}, which is not beneath the workspace root")]
    PathClimbsOut { manifest: String, path: String },
    #[error("no Cargo.toml is at or above {}", directory.display())]
    NoWorkspaceRoot { directory: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedLayout {
    NamedWorkspace,
    ForcedBuildScript,
    MacroWithCrateType,
    TargetEdition,
}

impl fmt::Display for UnsupportedLayout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            UnsupportedLayout::NamedWorkspace => "`package.workspace`",
            UnsupportedLayout::ForcedBuildScript => "`build = true`",
            UnsupportedLayout::MacroWithCrateType => "`proc-macro` beside a stated `crate-type`",
            UnsupportedLayout::TargetEdition => "a target with an `edition` of its own",
        })
    }
}

fn stating(stated: &Option<String>) -> String {
    match stated {
        Some(edition) => format!("states the edition {edition:?}"),
        None => "states no edition".to_owned(),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LockRefusal {
    #[error("{lock} does not parse: {reason}")]
    Unparsable { lock: String, reason: String },
    #[error("{lock} holds {entries} entries for the member {member}, where it holds exactly one")]
    EntryNotUnique {
        lock: String,
        member: PackageName,
        entries: usize,
    },
    #[error(
        "{lock} names {dependency} among the dependencies of {package}, and holds no entry for it"
    )]
    DependencyWithoutEntry {
        lock: String,
        package: String,
        dependency: String,
    },
}

#[derive(Debug)]
pub enum Fault {
    Absent,
    Disk(std::io::Error),
    NotUtf8,
    #[cfg(feature = "at-commit")]
    Git(git_reading::Unreadable),
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Absent => formatter.write_str("it is not there"),
            Fault::Disk(error) => fmt::Display::fmt(error, formatter),
            Fault::NotUtf8 => formatter.write_str("it is not UTF-8"),
            #[cfg(feature = "at-commit")]
            Fault::Git(unreadable) => fmt::Display::fmt(unreadable, formatter),
        }
    }
}

impl std::error::Error for Fault {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Fault::Absent | Fault::NotUtf8 => None,
            Fault::Disk(error) => Some(error),
            #[cfg(feature = "at-commit")]
            Fault::Git(unreadable) => Some(unreadable),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error(
    "the [package.metadata] of {member} does not read as the table its reader expects: {cause}"
)]
pub struct MetadataUnreadable {
    pub member: PackageName,
    #[source]
    pub cause: toml::de::Error,
}
