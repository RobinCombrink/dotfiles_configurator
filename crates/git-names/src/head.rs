use crate::commit::Commit;
use crate::reference::{BranchName, RefName};

/// What a checkout's `HEAD` stands on: a local branch, a commit with no branch, or a ref outside
/// `refs/heads/`, which is never taken for a branch.
///
/// ```
/// use git_names::{Head, RefName};
///
/// let on_a_note = RefName::try_from("refs/notes/ledger").expect("a ref");
///
/// assert_eq!(Head::from(on_a_note.clone()), Head::OtherRef(on_a_note));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    Branch(BranchName),
    Detached(Commit),
    OtherRef(RefName),
}

impl From<RefName> for Head {
    fn from(reference: RefName) -> Self {
        match reference.local_branch() {
            Some(branch) => Head::Branch(branch),
            None => Head::OtherRef(reference),
        }
    }
}

#[cfg(test)]
mod tests;
