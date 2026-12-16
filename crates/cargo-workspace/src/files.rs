use std::collections::BTreeMap;

use crate::MemberDirectory;
use crate::directory::MANIFEST;
use crate::refusal::Fault;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Directory,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub named: BTreeMap<String, Kind>,
    pub undecodable: Vec<Undecodable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecodable {
    pub lossy: String,
    pub crate_directory: bool,
}

pub trait Files {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Fault>;

    fn entries_in(&self, directory: &MemberDirectory) -> Result<Option<Listing>, Fault>;
}

pub struct Disk {
    root: std::path::PathBuf,
}

impl Disk {
    pub fn under(root: &std::path::Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    fn located(&self, path: &str) -> std::path::PathBuf {
        path.split('/')
            .filter(|part| !part.is_empty())
            .fold(self.root.clone(), |located, part| located.join(part))
    }
}

impl Files for Disk {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Fault> {
        let located = self.located(path);
        if located.is_dir() {
            return Ok(None);
        }
        match std::fs::read(&located) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Fault::Disk(error)),
        }
    }

    fn entries_in(&self, directory: &MemberDirectory) -> Result<Option<Listing>, Fault> {
        let located = directory.on_disk_under(&self.root);
        if !located.is_dir() {
            return Ok(None);
        }
        let listed = std::fs::read_dir(&located).map_err(Fault::Disk)?;
        let mut listing = Listing::default();
        for entry in listed {
            let entry = entry.map_err(Fault::Disk)?;
            let path = entry.path();
            let kind = match path.is_dir() {
                true => Kind::Directory,
                false => Kind::File,
            };
            match entry.file_name().into_string() {
                Ok(name) => {
                    listing.named.insert(name, kind);
                }
                Err(undecodable) => listing.undecodable.push(Undecodable {
                    lossy: undecodable.to_string_lossy().into_owned(),
                    crate_directory: path.join(MANIFEST).is_file(),
                }),
            }
        }
        Ok(Some(listing))
    }
}

#[cfg(feature = "at-commit")]
pub struct Listed<'tree, 'repository> {
    tree: &'tree git_reading::Tree<'repository>,
    directories: BTreeMap<String, BTreeMap<String, Kind>>,
    subtrees: BTreeMap<MemberDirectory, git_reading::TreeId>,
}

#[cfg(feature = "at-commit")]
impl<'tree, 'repository> Listed<'tree, 'repository> {
    pub fn of(tree: &'tree git_reading::Tree<'repository>) -> Result<Self, Fault> {
        use git_reading::Entry;

        let mut directories: BTreeMap<String, BTreeMap<String, Kind>> =
            BTreeMap::from([(String::new(), BTreeMap::new())]);
        let mut subtrees = BTreeMap::from([(MemberDirectory::root(), tree.id())]);
        for (path, entry) in tree.entries().map_err(Fault::Git)? {
            let (parent, name) = path.rsplit_once('/').unwrap_or(("", &path));
            let kind = match &entry {
                Entry::Tree(id) => {
                    if let Some(directory) = MemberDirectory::root().joined(&path) {
                        subtrees.insert(directory, *id);
                    }
                    directories.entry(path.clone()).or_default();
                    Kind::Directory
                }
                Entry::Commit(_) => Kind::Directory,
                Entry::Blob(_) | Entry::ExecutableBlob(_) | Entry::Symlink(_) => Kind::File,
            };
            directories
                .entry(parent.to_owned())
                .or_default()
                .insert(name.to_owned(), kind);
        }
        Ok(Self {
            tree,
            directories,
            subtrees,
        })
    }

    pub fn subtrees(self) -> BTreeMap<MemberDirectory, git_reading::TreeId> {
        self.subtrees
    }
}

#[cfg(feature = "at-commit")]
impl Files for Listed<'_, '_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Fault> {
        self.tree.blob(path).map_err(Fault::Git)
    }

    fn entries_in(&self, directory: &MemberDirectory) -> Result<Option<Listing>, Fault> {
        Ok(self
            .directories
            .get(directory.as_str())
            .map(|named| Listing {
                named: named.clone(),
                undecodable: Vec::new(),
            }))
    }
}
