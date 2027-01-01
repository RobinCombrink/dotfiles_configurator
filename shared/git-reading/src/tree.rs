use std::collections::BTreeMap;
use std::string::FromUtf8Error;

use gix::bstr::BString;
use gix::diff::tree::{Recorder, State};
use gix::objs::TreeRefIter;
use gix::traverse;

use crate::Repository;
use crate::entry::{Change, Entry, ObjectId};
use crate::tree_id::TreeId;
use crate::unreadable::{
    ComparisonError, DifferenceFault, EntriesFault, EntryFault, RawEntriesFault, Unreadable,
};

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
pub struct Tree<'repository> {
    pub(crate) read: gix::Tree<'repository>,
    pub(crate) repository: &'repository Repository,
}

impl Tree<'_> {
    pub fn blob(&self, path: &str) -> Result<Option<Vec<u8>>, Unreadable> {
        self.content_at(path)
            .map_err(|error| self.entry_unreadable(path, error))
    }

    pub fn entry(&self, path: &str) -> Result<Option<Entry>, Unreadable> {
        self.entry_at(path)
            .map_err(|error| self.entry_unreadable(path, error))
    }

    pub fn entries(&self) -> Result<BTreeMap<String, Entry>, Unreadable> {
        self.listed().map_err(|fault| Unreadable::Entries {
            of: self.id(),
            fault,
        })
    }

    pub fn raw_entries(&self) -> Result<BTreeMap<Vec<u8>, Entry>, Unreadable> {
        let recorded = self.recorded().map_err(|error| Unreadable::RawEntries {
            of: self.id(),
            fault: self.repository.met::<RawEntriesFault>(error),
        })?;
        Ok(recorded
            .into_iter()
            .map(|entry| (entry.filepath.into(), Entry::of(entry.mode, entry.oid)))
            .collect())
    }

    pub fn diff(&self, to: &Tree<'_>) -> Result<BTreeMap<String, Change>, Unreadable> {
        self.changes_to(to).map_err(|fault| Unreadable::Difference {
            from: self.id(),
            to: to.id(),
            fault,
        })
    }

    pub fn id(&self) -> TreeId {
        TreeId(self.read.id)
    }

    fn entry_unreadable(&self, path: &str, error: gix::Error) -> Unreadable {
        Unreadable::Entry {
            at: path.to_owned(),
            beneath: self.id(),
            fault: self.repository.met::<EntryFault>(error),
        }
    }

    fn content_at(&self, path: &str) -> gix::Result<Option<Vec<u8>>> {
        match self.entry_at(path)? {
            Some(
                Entry::Blob(ObjectId(blob))
                | Entry::ExecutableBlob(ObjectId(blob))
                | Entry::Symlink(ObjectId(blob)),
            ) => Ok(Some(self.repository.opened.find_blob(blob)?.take_data())),
            Some(Entry::Tree(_) | Entry::Commit(_)) | None => Ok(None),
        }
    }

    fn entry_at(&self, path: &str) -> gix::Result<Option<Entry>> {
        let mut found = Entry::Tree(self.id());
        for name in path.split('/') {
            let Entry::Tree(TreeId(tree)) = found else {
                return Ok(None);
            };
            match named_in(&self.repository.opened.find_tree(tree)?, name)? {
                Some(entry) => found = entry,
                None => return Ok(None),
            }
        }
        Ok(Some(found))
    }

    fn recorded(&self) -> gix::Result<Vec<traverse::tree::recorder::Entry>> {
        let mut recorder = traverse::tree::Recorder::default();
        traverse::tree::breadthfirst(
            TreeRefIter::from_bytes(&self.read.data, self.read.id.kind()),
            traverse::tree::breadthfirst::State::default(),
            &self.repository.opened,
            &mut recorder,
        )?;
        Ok(recorder.records)
    }

    fn listed(&self) -> Result<BTreeMap<String, Entry>, EntriesFault> {
        self.recorded()
            .map_err(|error| self.repository.met::<EntriesFault>(error))?
            .into_iter()
            .map(|entry| Ok((path_of(entry.filepath)?, Entry::of(entry.mode, entry.oid))))
            .collect::<Result<_, FromUtf8Error>>()
            .map_err(EntriesFault::NotUtf8)
    }

    fn changes_to(&self, to: &Tree<'_>) -> Result<BTreeMap<String, Change>, DifferenceFault> {
        let mut recorder = Recorder::default();
        gix::diff::tree(
            TreeRefIter::from_bytes(&self.read.data, self.read.id.kind()),
            TreeRefIter::from_bytes(&to.read.data, to.read.id.kind()),
            State::default(),
            &self.repository.opened,
            &mut recorder,
        )
        .map_err(|error| match error {
            gix::diff::tree::Error::Failure(error) => self.repository.met(error),
            cancelled @ gix::diff::tree::Error::Cancelled => {
                DifferenceFault::Comparison(ComparisonError::of(cancelled))
            }
        })?;
        recorder
            .records
            .into_iter()
            .filter_map(Change::beneath_the_trees)
            .map(|(path, change)| Ok((path_of(path)?, change)))
            .collect::<Result<_, FromUtf8Error>>()
            .map_err(DifferenceFault::NotUtf8)
    }
}

fn named_in(tree: &gix::Tree<'_>, name: &str) -> gix::Result<Option<Entry>> {
    for entry in tree.iter() {
        let entry = entry?;
        if entry.filename() == name {
            return Ok(Some(Entry::of(entry.mode(), entry.object_id())));
        }
    }
    Ok(None)
}

fn path_of(path: BString) -> Result<String, FromUtf8Error> {
    String::from_utf8(path.into())
}

#[cfg(test)]
mod tests;
