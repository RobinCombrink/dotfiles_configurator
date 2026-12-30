use std::collections::BTreeMap;

use gix::bstr::BString;
use gix::diff::tree::{Recorder, State};
use gix::objs::TreeRefIter;
use gix::traverse;

use crate::entry::{Change, Entry, ObjectId};
use crate::tree_id::TreeId;
use crate::unreadable::{Fault, Reading, Unreadable};

/// A commit's tree, readable only while its repository is open.
///
/// ```
/// use git_names::Revision;
/// use git_reading::Repository;
///
/// let mut seeding = seeding::seeding!();
/// let seeded = git_seeding::a_repository(&mut seeding);
/// git_seeding::a_commit(&mut seeding)
///     .holding("ledger/entries.txt", "one\n")
///     .made_in(seeded.path());
///
/// let repository = Repository::open(seeded.path()).expect("a repository");
/// let head = repository.resolve(&Revision::Head).expect("HEAD reads").expect("a commit");
/// let tree = repository.tree(&head).expect("the tree reads").expect("HEAD's tree");
///
/// assert_eq!(tree.blob("ledger/entries.txt").expect("it reads"), Some(b"one\n".to_vec()));
/// assert_eq!(tree.blob("ledger/absent.txt").expect("it reads"), None);
/// ```
///
/// ```compile_fail,E0505
/// use git_names::Commit;
/// use git_reading::Repository;
///
/// fn read(repository: Repository, head: Commit) {
///     let tree = repository.tree(&head).expect("the tree reads").expect("HEAD's tree");
///     drop(repository);
///     tree.entries().expect("the entries read");
/// }
/// ```
#[derive(Debug)]
pub struct Tree<'repository>(pub(crate) gix::Tree<'repository>);

impl Tree<'_> {
    pub fn blob(&self, path: &str) -> Result<Option<Vec<u8>>, Unreadable> {
        self.content_at(path).map_err(
            Reading::Entry {
                at: path.to_owned(),
                beneath: self.id(),
            }
            .failed_in(self.0.repo),
        )
    }

    pub fn entry(&self, path: &str) -> Result<Option<Entry>, Unreadable> {
        self.entry_at(path).map_err(
            Reading::Entry {
                at: path.to_owned(),
                beneath: self.id(),
            }
            .failed_in(self.0.repo),
        )
    }

    pub fn entries(&self) -> Result<BTreeMap<String, Entry>, Unreadable> {
        self.listed()
            .map_err(Reading::Entries { of: self.id() }.failed_in(self.0.repo))
    }

    pub fn diff(&self, to: &Tree<'_>) -> Result<BTreeMap<String, Change>, Unreadable> {
        self.changes_to(to).map_err(
            Reading::Difference {
                from: self.id(),
                to: to.id(),
            }
            .failed_in(self.0.repo),
        )
    }

    pub fn id(&self) -> TreeId {
        TreeId(self.0.id)
    }

    fn content_at(&self, path: &str) -> Result<Option<Vec<u8>>, Fault> {
        match self.entry_at(path)? {
            Some(
                Entry::Blob(ObjectId(blob))
                | Entry::ExecutableBlob(ObjectId(blob))
                | Entry::Symlink(ObjectId(blob)),
            ) => Ok(Some(self.0.repo.find_blob(blob)?.take_data())),
            Some(Entry::Tree(_) | Entry::Commit(_)) | None => Ok(None),
        }
    }

    fn entry_at(&self, path: &str) -> Result<Option<Entry>, Fault> {
        let mut found = Entry::Tree(self.id());
        for name in path.split('/') {
            let Entry::Tree(TreeId(tree)) = found else {
                return Ok(None);
            };
            match named_in(&self.0.repo.find_tree(tree)?, name)? {
                Some(entry) => found = entry,
                None => return Ok(None),
            }
        }
        Ok(Some(found))
    }

    fn listed(&self) -> Result<BTreeMap<String, Entry>, Fault> {
        let mut recorder = traverse::tree::Recorder::default();
        traverse::tree::breadthfirst(
            TreeRefIter::from_bytes(&self.0.data, self.0.id.kind()),
            traverse::tree::breadthfirst::State::default(),
            self.0.repo,
            &mut recorder,
        )?;
        recorder
            .records
            .into_iter()
            .map(|entry| Ok((path_of(entry.filepath)?, Entry::of(entry.mode, entry.oid))))
            .collect()
    }

    fn changes_to(&self, to: &Tree<'_>) -> Result<BTreeMap<String, Change>, Fault> {
        let mut recorder = Recorder::default();
        gix::diff::tree(
            TreeRefIter::from_bytes(&self.0.data, self.0.id.kind()),
            TreeRefIter::from_bytes(&to.0.data, to.0.id.kind()),
            State::default(),
            self.0.repo,
            &mut recorder,
        )?;
        recorder
            .records
            .into_iter()
            .filter_map(Change::beneath_the_trees)
            .map(|(path, change)| Ok((path_of(path)?, change)))
            .collect()
    }
}

fn named_in(tree: &gix::Tree<'_>, name: &str) -> Result<Option<Entry>, Fault> {
    for entry in tree.iter() {
        let entry = entry?;
        if entry.filename() == name {
            return Ok(Some(Entry::of(entry.mode(), entry.object_id())));
        }
    }
    Ok(None)
}

fn path_of(path: BString) -> Result<String, Fault> {
    Ok(String::from_utf8(path.into())?)
}

#[cfg(test)]
mod tests;
