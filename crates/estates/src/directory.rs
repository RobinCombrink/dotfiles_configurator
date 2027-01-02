use std::{
    io,
    path::{Component, Path, PathBuf},
};

use machine_manifest_document::EstateName;
use platform::Platform;

/// The directory an access is asked from, normalised lexically: made absolute, any `\\?\`
/// verbatim prefix stripped as `dunce` strips it, and each `..` folded into the component before
/// it. A relative path is refused rather than resolved against the working directory.
///
/// ```
/// use std::path::PathBuf;
///
/// use estates::Directory;
///
/// let root = if cfg!(windows) { r"C:\Repositories" } else { "/Repositories" };
/// let asked = Directory::try_from(PathBuf::from(root).join("work").join("..").join("personal"))
///     .expect("an absolute directory");
///
/// assert_eq!(asked.as_path(), PathBuf::from(root).join("personal"));
/// assert!(Directory::try_from(PathBuf::from("personal")).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directory(PathBuf);

#[derive(Debug, thiserror::Error)]
pub enum DirectoryRefused {
    #[error(
        "{} is a relative directory, and an access is asked from an absolute one",
        .0.display()
    )]
    Relative(PathBuf),
    #[error("{} could not be made absolute: {cause}", .path.display())]
    NotAbsolute { path: PathBuf, cause: io::Error },
}

impl TryFrom<PathBuf> for Directory {
    type Error = DirectoryRefused;

    fn try_from(path: PathBuf) -> Result<Self, Self::Error> {
        if !path.is_absolute() {
            return Err(DirectoryRefused::Relative(path));
        }
        let absolute = std::path::absolute(&path)
            .map_err(|cause| DirectoryRefused::NotAbsolute { path, cause })?;
        Ok(Self(lexically_normalised(dunce::simplified(&absolute))))
    }
}

impl Directory {
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// The root of an estate whose repositories root this directory is.
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use estates::Directory;
    /// use machine_manifest_document::EstateName;
    ///
    /// let root = if cfg!(windows) { r"C:\Repositories" } else { "/Repositories" };
    /// let repositories_root = Directory::try_from(PathBuf::from(root)).expect("absolute");
    ///
    /// assert_eq!(
    ///     repositories_root.estate_root(&EstateName::try_from("work").unwrap()).as_path(),
    ///     PathBuf::from(root).join("work")
    /// );
    /// ```
    pub fn estate_root(&self, estate: &EstateName) -> Self {
        Self(self.0.join(estate.as_str()))
    }

    pub(crate) fn is_at_or_beneath(&self, root: &Path, platform: Platform) -> bool {
        at_or_beneath(&self.0, root, platform)
    }
}

pub(crate) fn at_or_beneath(path: &Path, root: &Path, platform: Platform) -> bool {
    let mut held = path.components();
    root.components().all(|wanted| {
        held.next()
            .is_some_and(|component| same_component(component, wanted, platform))
    })
}

fn same_component(one: Component<'_>, other: Component<'_>, platform: Platform) -> bool {
    match platform {
        Platform::Windows => one.as_os_str().eq_ignore_ascii_case(other.as_os_str()),
        Platform::Elsewhere => one == other,
    }
}

/// A path with each `.` dropped and each `..` folded into the component before it, stopping at
/// the root, without asking the file system.
///
/// ```
/// use std::path::Path;
///
/// use estates::lexically_normalised;
///
/// assert_eq!(
///     lexically_normalised(Path::new("/repositories/./work/../personal")),
///     Path::new("/repositories/personal")
/// );
/// assert_eq!(lexically_normalised(Path::new("/../work")), Path::new("/work"));
/// ```
pub fn lexically_normalised(path: &Path) -> PathBuf {
    let mut kept: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if let Some(Component::Normal(_)) = kept.last() {
                    kept.pop();
                }
            }
            _ => kept.push(component),
        }
    }
    kept.iter().collect()
}

#[cfg(test)]
mod tests;
