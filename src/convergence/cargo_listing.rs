use {
    crate::convergence::UnreadableReason,
    configuration::{CrateVersion, PackageName, Tool},
    std::{
        borrow::Borrow,
        path::{Component, Path},
    },
    url::Url,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledCrate {
    pub crate_name: PackageName,
    pub version: CrateVersion,
    pub source: InstalledFrom,
    pub binary_files: Vec<BinaryFileName>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct BinaryFileName(String);

impl BinaryFileName {
    pub fn named(listed: &str) -> Option<Self> {
        let mut components = Path::new(listed).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(name)), None) if name == listed => {
                Some(Self(listed.to_owned()))
            }
            _ => None,
        }
    }
}

impl Borrow<str> for BinaryFileName {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for BinaryFileName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstalledFrom {
    Registry,
    Path(String),
    Git(GitSource),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitSource {
    pub listed: Url,
    pub commit: String,
}

impl GitSource {
    pub fn repository_url(&self) -> &str {
        let listed = self.listed.as_str();
        listed.split_once('?').map_or(listed, |(url, _)| url)
    }
}

impl InstalledFrom {
    fn named_by(source: &str) -> Option<Self> {
        match source.rsplit_once('#') {
            Some((listed, commit)) if listed.contains("://") => {
                Some(InstalledFrom::Git(GitSource {
                    listed: Url::parse(listed).ok()?,
                    commit: commit.to_owned(),
                }))
            }
            _ => Some(InstalledFrom::Path(source.to_owned())),
        }
    }
}

impl std::fmt::Display for InstalledFrom {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstalledFrom::Registry => formatter.write_str("the registry"),
            InstalledFrom::Path(path) => formatter.write_str(path),
            InstalledFrom::Git(source) => {
                write!(
                    formatter,
                    "{} at {}",
                    source.repository_url(),
                    source.commit
                )
            }
        }
    }
}

// 2026-10-05: `cargo install --list` names each crate on a line of its own, as `<name> v<version>:`
// for one from the registry, `<name> v<version> (<folder>):` for one from a folder and
// `<name> v<version> (<url>#<short commit>):` for one from git, with each binary file it installed
// indented beneath. cargo 1.99.0 on Windows 11.
pub fn installed_crates(listing: &str) -> Result<Vec<InstalledCrate>, UnreadableReason> {
    let mut lines = listing
        .lines()
        .filter(|line| !line.trim().is_empty())
        .peekable();
    let mut crates = Vec::new();
    while let Some(heading) = lines.next() {
        let binary_files =
            std::iter::from_fn(|| lines.next_if(|line| line.starts_with(char::is_whitespace)))
                .map(|line| BinaryFileName::named(line.trim()).ok_or_else(|| unreadable(line)))
                .collect::<Result<_, _>>()?;
        crates.push(crate_headed(heading, binary_files).ok_or_else(|| unreadable(heading))?);
    }
    Ok(crates)
}

fn unreadable(line: &str) -> UnreadableReason {
    UnreadableReason::ListsAnUnreadableLine {
        tool: Tool::Cargo,
        line: line.to_owned(),
    }
}

fn crate_headed(heading: &str, binary_files: Vec<BinaryFileName>) -> Option<InstalledCrate> {
    let (name, remainder) = heading.trim_end().strip_suffix(':')?.split_once(' ')?;
    let (version, source) = match remainder.split_once(" (") {
        Some((version, source)) => (version, InstalledFrom::named_by(source.strip_suffix(')')?)?),
        None => (remainder, InstalledFrom::Registry),
    };

    Some(InstalledCrate {
        crate_name: PackageName::try_from(name).ok()?,
        version: CrateVersion::try_from(version.strip_prefix('v')?).ok()?,
        source,
        binary_files,
    })
}

#[cfg(test)]
mod tests;
