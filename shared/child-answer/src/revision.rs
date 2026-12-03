use std::fmt;
use std::path::Path;

use git_names::{Commit, NotACommit, Revision};

use crate::git_environment::git_in;
use crate::{Answered, CouldNotAsk, NotText, Refused};

const NOT_AN_ANCESTOR: i32 = 1;

#[derive(Debug)]
pub enum Unresolved {
    CouldNotAsk(CouldNotAsk),
    Refused(Refused),
    NotText(NotText),
    NotACommit(NotACommit),
}

impl fmt::Display for Unresolved {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unresolved::CouldNotAsk(could_not_ask) => could_not_ask.fmt(formatter),
            Unresolved::Refused(refused) => refused.fmt(formatter),
            Unresolved::NotText(not_text) => not_text.fmt(formatter),
            Unresolved::NotACommit(not_a_commit) => {
                write!(formatter, "git rev-parse answered {not_a_commit}")
            }
        }
    }
}

impl std::error::Error for Unresolved {}

/// ```
/// use child_answer::revision::resolved;
/// use git_names::Revision;
///
/// let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
///
/// let head = resolved(here, &Revision::Head).expect("this checkout has a HEAD");
///
/// assert_eq!(head.as_str().len(), 40);
/// ```
pub fn resolved(directory: &Path, revision: &Revision) -> Result<Commit, Unresolved> {
    let peeled = format!("{revision}^{{commit}}");
    let answered = git_in(directory, &["rev-parse", "--verify", "--quiet", &peeled])
        .map_err(Unresolved::CouldNotAsk)?;
    commit_named_by(answered)
}

fn commit_named_by(answered: Answered) -> Result<Commit, Unresolved> {
    let answered = answered.required().map_err(Unresolved::Refused)?;
    let said = answered.said().map_err(Unresolved::NotText)?;
    Commit::try_from(said.trim()).map_err(Unresolved::NotACommit)
}

#[derive(Debug)]
pub enum AncestryUnanswered {
    CouldNotAsk(CouldNotAsk),
    Refused(Refused),
}

impl AncestryUnanswered {
    pub fn complaint(&self) -> String {
        match self {
            AncestryUnanswered::CouldNotAsk(could_not_ask) => could_not_ask.to_string(),
            AncestryUnanswered::Refused(refused) => refused.complaint().to_owned(),
        }
    }
}

impl fmt::Display for AncestryUnanswered {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AncestryUnanswered::CouldNotAsk(could_not_ask) => could_not_ask.fmt(formatter),
            AncestryUnanswered::Refused(refused) => refused.fmt(formatter),
        }
    }
}

impl std::error::Error for AncestryUnanswered {}

pub fn holds(directory: &Path, commit: &Commit) -> Result<bool, CouldNotAsk> {
    let peeled = format!("{commit}^{{commit}}");
    Ok(git_in(directory, &["cat-file", "-e", &peeled])?.succeeded())
}

pub fn contains(
    directory: &Path,
    descendant: &Revision,
    ancestor: &Commit,
) -> Result<bool, AncestryUnanswered> {
    let descendant = descendant.to_string();
    let answered = git_in(
        directory,
        &[
            "merge-base",
            "--is-ancestor",
            ancestor.as_str(),
            &descendant,
        ],
    )
    .map_err(AncestryUnanswered::CouldNotAsk)?;
    containment(answered)
}

fn containment(answered: Answered) -> Result<bool, AncestryUnanswered> {
    if answered.status.code() == Some(NOT_AN_ANCESTOR) {
        return Ok(false);
    }
    answered.required().map_err(AncestryUnanswered::Refused)?;
    Ok(true)
}

#[cfg(test)]
mod tests;
