use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use git_reading::{Entry, ObjectId, RepositoryFault, TreeId, Unreadable};

use crate::files::CommitFiles;
use crate::{AtCommit, Workspace};

type Contents = BTreeMap<Vec<u8>, Vec<u8>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    Entries,
    Content(&'static str),
}

#[derive(Debug, Clone, Default)]
pub struct Committed {
    contents: Contents,
    lost: Option<Lost>,
}

impl Committed {
    pub fn holding(mut self, path: impl AsRef<[u8]>, content: &str) -> Self {
        self.contents
            .insert(path.as_ref().to_owned(), content.as_bytes().to_owned());
        self
    }

    pub fn losing(self, lost: Lost) -> Self {
        Self {
            lost: Some(lost),
            ..self
        }
    }

    pub fn workspace(&self) -> Workspace<AtCommit> {
        Workspace::load(self)
            .unwrap_or_else(|refusal| panic!("the committed files do not load: {refusal}"))
    }

    fn tree_beneath(&self, directory: &[u8]) -> TreeId {
        let prefix = [directory, b"/"].concat();
        let beneath: Contents = self
            .contents
            .iter()
            .filter_map(|(path, content)| {
                Some((path.strip_prefix(prefix.as_slice())?.to_owned(), content))
            })
            .map(|(path, content)| (path, content.clone()))
            .collect();
        tree_of(&beneath)
    }
}

pub fn unreadable() -> Unreadable {
    Unreadable::Repository {
        holding: "shared.git".into(),
        fault: RepositoryFault::OwnedByAnotherUser,
    }
}

fn tree_of(contents: &Contents) -> TreeId {
    TreeId::try_from(named_for(contents).as_str()).expect("forty hexadecimal digits")
}

fn named_for(content: &impl Hash) -> String {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    format!("{:040x}", hasher.finish())
}

impl CommitFiles for Committed {
    fn tree_id(&self) -> TreeId {
        tree_of(&self.contents)
    }

    fn entries(&self) -> Result<BTreeMap<Vec<u8>, Entry>, Unreadable> {
        if self.lost == Some(Lost::Entries) {
            return Err(unreadable());
        }
        let mut entries = BTreeMap::new();
        for (path, content) in &self.contents {
            let separators = path.iter().enumerate().filter(|(_, byte)| **byte == b'/');
            for (separator, _) in separators {
                let directory = &path[..separator];
                entries.insert(
                    directory.to_owned(),
                    Entry::Tree(self.tree_beneath(directory)),
                );
            }
            let blob = ObjectId::try_from(named_for(content).as_str()).expect("forty digits");
            entries.insert(path.clone(), Entry::Blob(blob));
        }
        Ok(entries)
    }

    fn content_at(&self, path: &str) -> Result<Option<Vec<u8>>, Unreadable> {
        match self.lost {
            Some(Lost::Content(lost)) if lost == path => Err(unreadable()),
            Some(Lost::Entries | Lost::Content(_)) | None => {
                Ok(self.contents.get(path.as_bytes()).cloned())
            }
        }
    }
}
