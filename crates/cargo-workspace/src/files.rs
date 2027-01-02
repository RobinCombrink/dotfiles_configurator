use std::collections::BTreeMap;

use crate::MemberDirectory;
use crate::directory::{MANIFEST, placed_under};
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
}

impl Files for Disk {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Fault> {
        let located = placed_under(&self.root, path);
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
pub trait CommitFiles {
    fn tree_id(&self) -> git_reading::TreeId;

    fn entries(&self) -> Result<BTreeMap<Vec<u8>, git_reading::Entry>, git_reading::Unreadable>;

    fn content_at(&self, path: &str) -> Result<Option<Vec<u8>>, git_reading::Unreadable>;
}

#[cfg(feature = "at-commit")]
impl CommitFiles for git_reading::Tree<'_> {
    fn tree_id(&self) -> git_reading::TreeId {
        self.id()
    }

    fn entries(&self) -> Result<BTreeMap<Vec<u8>, git_reading::Entry>, git_reading::Unreadable> {
        self.raw_entries()
    }

    fn content_at(&self, path: &str) -> Result<Option<Vec<u8>>, git_reading::Unreadable> {
        self.blob(path)
    }
}

#[cfg(feature = "at-commit")]
pub struct Listed<'commit, Committed> {
    files: &'commit Committed,
    directories: BTreeMap<String, Listing>,
    subtrees: BTreeMap<MemberDirectory, git_reading::TreeId>,
}

#[cfg(feature = "at-commit")]
impl<'commit, Committed: CommitFiles> Listed<'commit, Committed> {
    pub fn of(files: &'commit Committed) -> Result<Self, Fault> {
        use git_reading::Entry;

        let entries = files.entries().map_err(Fault::Git)?;
        let holds_a_file = |path: &[u8]| {
            entries.get(path).is_some_and(|entry| match entry {
                Entry::Blob(_) | Entry::ExecutableBlob(_) | Entry::Symlink(_) => true,
                Entry::Tree(_) | Entry::Commit(_) => false,
            })
        };
        let mut directories = BTreeMap::from([(String::new(), Listing::default())]);
        let mut subtrees = BTreeMap::from([(MemberDirectory::root(), files.tree_id())]);
        for (raw, entry) in &entries {
            let Ok(path) = std::str::from_utf8(raw) else {
                if let Some((parent, name)) = undecodable_in_its_directory(raw) {
                    let manifest = [raw.as_slice(), b"/", MANIFEST.as_bytes()].concat();
                    directories
                        .entry(parent.to_owned())
                        .or_default()
                        .undecodable
                        .push(Undecodable {
                            lossy: String::from_utf8_lossy(name).into_owned(),
                            crate_directory: holds_a_file(&manifest),
                        });
                }
                continue;
            };
            let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
            let kind = match entry {
                Entry::Tree(id) => {
                    if let Some(directory) = MemberDirectory::root().joined(path) {
                        subtrees.insert(directory, *id);
                    }
                    directories.entry(path.to_owned()).or_default();
                    Kind::Directory
                }
                Entry::Commit(_) => Kind::Directory,
                Entry::Blob(_) | Entry::ExecutableBlob(_) | Entry::Symlink(_) => Kind::File,
            };
            directories
                .entry(parent.to_owned())
                .or_default()
                .named
                .insert(name.to_owned(), kind);
        }
        Ok(Self {
            files,
            directories,
            subtrees,
        })
    }

    pub fn subtrees(self) -> BTreeMap<MemberDirectory, git_reading::TreeId> {
        self.subtrees
    }
}

#[cfg(feature = "at-commit")]
impl<Committed: CommitFiles> Files for Listed<'_, Committed> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Fault> {
        self.files.content_at(path).map_err(Fault::Git)
    }

    fn entries_in(&self, directory: &MemberDirectory) -> Result<Option<Listing>, Fault> {
        Ok(self.directories.get(directory.as_str()).cloned())
    }
}

#[cfg(feature = "at-commit")]
fn undecodable_in_its_directory(path: &[u8]) -> Option<(&str, &[u8])> {
    let (parent, name) = match path.iter().rposition(|byte| *byte == b'/') {
        Some(separator) => (&path[..separator], &path[separator + 1..]),
        None => (&path[..0], path),
    };
    Some((std::str::from_utf8(parent).ok()?, name))
}
