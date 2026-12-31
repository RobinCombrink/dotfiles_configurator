use git_names::Commit;
use gix::objs::Kind;

use crate::unreadable::{PresenceFault, ShallownessFault, StoreError, Unreadable};
use crate::{ObjectKind, Repository};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Present,
    NotACommit { kind: ObjectKind },
    Absent,
}

impl Repository {
    pub fn presence(&self, commit: &Commit) -> Result<Presence, Unreadable> {
        let kind = self
            .kind_held(commit)
            .map_err(|error| Unreadable::Presence {
                of: commit.clone(),
                fault: PresenceFault::Store(StoreError::of(error)),
            })?;
        Ok(match kind {
            None => Presence::Absent,
            Some(Kind::Commit) => Presence::Present,
            Some(Kind::Blob) => Presence::NotACommit {
                kind: ObjectKind::Blob,
            },
            Some(Kind::Tree) => Presence::NotACommit {
                kind: ObjectKind::Tree,
            },
            Some(Kind::Tag) => Presence::NotACommit {
                kind: ObjectKind::Tag,
            },
        })
    }

    pub fn is_shallow(&self) -> Result<bool, Unreadable> {
        self.opened
            .is_shallow()
            .map_err(|error| Unreadable::Shallowness {
                fault: ShallownessFault::Store(StoreError::of(error)),
            })
    }

    fn kind_held(&self, commit: &Commit) -> gix::Result<Option<Kind>> {
        let named = gix::ObjectId::from_hex(commit.as_str().as_bytes())?;
        Ok(self
            .opened
            .try_find_header(named)?
            .map(|header| header.kind()))
    }
}

#[cfg(test)]
mod tests;
