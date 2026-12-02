use std::fmt;

use crate::commit::Commit;

const UNLANDED_MARK: &str = "+ ";

const LANDED_MARK: &str = "- ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlandedCommit {
    commit: Commit,
    subject: String,
}

impl UnlandedCommit {
    pub fn commit(&self) -> &Commit {
        &self.commit
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableCherryLine(String);

impl fmt::Display for UnreadableCherryLine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "git cherry -v printed a line that is not a marked commit and its subject: {}",
            self.0
        )
    }
}

impl std::error::Error for UnreadableCherryLine {}

/// ```
/// use git_names::cherry::unlanded_commits;
///
/// let unlanded = unlanded_commits(concat!(
///     "- 1111111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa chore: landed\n",
///     "+ 2222222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb feat: add the ledger\n",
/// ))
/// .expect("every line is a marked commit");
///
/// assert_eq!(unlanded.len(), 1);
/// assert_eq!(unlanded[0].commit().abbreviated(), "2222222222");
/// assert_eq!(unlanded[0].subject(), "feat: add the ledger");
/// ```
pub fn unlanded_commits(verbose_cherry: &str) -> Result<Vec<UnlandedCommit>, UnreadableCherryLine> {
    let mut unlanded = Vec::new();
    for line in verbose_cherry.lines() {
        if line.starts_with(LANDED_MARK) {
            continue;
        }
        let Some(listed) = line.strip_prefix(UNLANDED_MARK) else {
            return Err(UnreadableCherryLine(line.to_owned()));
        };
        let (object, subject) = match listed.split_once(' ') {
            Some(object_and_subject) => object_and_subject,
            None => (listed, ""),
        };
        let Ok(commit) = Commit::try_from(object) else {
            return Err(UnreadableCherryLine(line.to_owned()));
        };
        unlanded.push(UnlandedCommit {
            commit,
            subject: subject.to_owned(),
        });
    }
    Ok(unlanded)
}

#[cfg(test)]
mod tests;
