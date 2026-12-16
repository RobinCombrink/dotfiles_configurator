use std::fmt;
use std::path::{Component, Path, PathBuf};

pub(crate) const MANIFEST: &str = "Cargo.toml";

/// A directory beneath the workspace root, named relative to it with `/` between its parts and
/// no `.` or `..` left in it. The root itself is the empty name.
///
/// ```
/// use cargo_workspace::MemberDirectory;
///
/// let member = MemberDirectory::root().joined("tools/./gate/../stop-gate").expect("inside the root");
///
/// assert_eq!(member.as_str(), "tools/stop-gate");
/// assert_eq!(member.manifest(), "tools/stop-gate/Cargo.toml");
/// assert!(member.joined("../../..").is_none());
/// assert!(MemberDirectory::root().joined("/etc").is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct MemberDirectory(String);

impl MemberDirectory {
    pub fn root() -> Self {
        Self(String::new())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    pub fn manifest(&self) -> String {
        self.beneath(MANIFEST)
    }

    pub fn beneath(&self, name: &str) -> String {
        match self.is_root() {
            true => name.to_owned(),
            false => format!("{}/{name}", self.0),
        }
    }

    pub fn on_disk_under(&self, root: &Path) -> PathBuf {
        placed_under(root, &self.0)
    }

    pub fn contains(&self, path: &str) -> bool {
        self.beneath_self(path).is_some()
    }

    pub(crate) fn climbing(&self) -> impl Iterator<Item = (Self, Self)> + '_ {
        let parts: Vec<&str> = self.0.split('/').filter(|part| !part.is_empty()).collect();
        (0..=parts.len()).rev().map(move |depth| {
            (
                Self(parts[..depth].join("/")),
                Self(parts[depth..].join("/")),
            )
        })
    }

    fn beneath_self<'path>(&self, path: &'path str) -> Option<&'path str> {
        match self.is_root() {
            true => Some(path),
            false if path == self.0 => Some(""),
            false => path
                .strip_prefix(&self.0)
                .and_then(|rest| rest.strip_prefix('/')),
        }
    }

    pub fn joined(&self, declared: &str) -> Option<Self> {
        let forward = declared.replace('\\', "/");
        if forward.starts_with('/') || forward.contains(':') {
            return None;
        }

        let mut parts: Vec<&str> = Vec::new();
        for part in self.0.split('/').chain(forward.split('/')) {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                named => parts.push(named),
            }
        }
        Some(Self(parts.join("/")))
    }

    pub fn of_relative(path: &Path) -> Option<Self> {
        let mut parts = Vec::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => parts.push(part.to_str()?.to_owned()),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
            }
        }
        Some(Self(parts.join("/")))
    }

    pub fn parent(&self) -> Option<Self> {
        if self.is_root() {
            return None;
        }
        Some(Self(
            self.0
                .rsplit_once('/')
                .map_or_else(String::new, |(parent, _)| parent.to_owned()),
        ))
    }
}

pub(crate) fn normalised(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match (component, parts.last()) {
            (Component::CurDir, _) => {}
            (Component::ParentDir, Some(Component::Normal(_))) => {
                parts.pop();
            }
            (Component::ParentDir, Some(Component::RootDir | Component::Prefix(_))) => {}
            (component, _) => parts.push(component),
        }
    }
    parts.iter().collect()
}

pub(crate) fn placed_under(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

impl fmt::Display for MemberDirectory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.is_root() {
            true => formatter.write_str("."),
            false => formatter.write_str(&self.0),
        }
    }
}

#[cfg(test)]
mod tests;
