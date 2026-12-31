use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::process::Command;

use child_answer::git_environment::git_command;
use child_answer::{Answered, CouldNotAsk, NotText, Refused, ask, ask_feeding};
use git_names::{Commit, NotACommit, NotARefName, RefName, Revision};

use super::{Answers, tracked_spelled};
use crate::ObjectId;

const NAMES_NOTHING: i32 = 1;
const NO_MERGE_BASE: i32 = 1;
const BLOB: &str = "blob";
const MISSING: &str = "missing";
const THIS_REPOSITORY: &str = ".";

#[derive(Debug)]
pub enum GitUnanswered {
    CouldNotAsk(CouldNotAsk),
    Refused(Refused),
    NotText(NotText),
    NotACommit(NotACommit),
    NotARefName(NotARefName),
    Unrecognised { record: String },
}

impl fmt::Display for GitUnanswered {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitUnanswered::CouldNotAsk(error) => error.fmt(formatter),
            GitUnanswered::Refused(error) => error.fmt(formatter),
            GitUnanswered::NotText(error) => error.fmt(formatter),
            GitUnanswered::NotACommit(error) => error.fmt(formatter),
            GitUnanswered::NotARefName(error) => error.fmt(formatter),
            GitUnanswered::Unrecognised { record } => {
                write!(
                    formatter,
                    "git answered a record this could not read: {record:?}"
                )
            }
        }
    }
}

impl std::error::Error for GitUnanswered {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            GitUnanswered::CouldNotAsk(error) => Some(error),
            GitUnanswered::Refused(error) => Some(error),
            GitUnanswered::NotText(error) => Some(error),
            GitUnanswered::NotACommit(error) => Some(error),
            GitUnanswered::NotARefName(error) => Some(error),
            GitUnanswered::Unrecognised { .. } => None,
        }
    }
}

impl From<CouldNotAsk> for GitUnanswered {
    fn from(error: CouldNotAsk) -> Self {
        GitUnanswered::CouldNotAsk(error)
    }
}

impl From<Refused> for GitUnanswered {
    fn from(error: Refused) -> Self {
        GitUnanswered::Refused(error)
    }
}

impl From<NotText> for GitUnanswered {
    fn from(error: NotText) -> Self {
        GitUnanswered::NotText(error)
    }
}

impl From<NotACommit> for GitUnanswered {
    fn from(error: NotACommit) -> Self {
        GitUnanswered::NotACommit(error)
    }
}

impl From<NotARefName> for GitUnanswered {
    fn from(error: NotARefName) -> Self {
        GitUnanswered::NotARefName(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lineage {
    pub(super) commit: Commit,
    pub(super) parents: Vec<Commit>,
}

impl Lineage {
    pub(super) fn merged_pairs(&self) -> impl Iterator<Item = (&Commit, &Commit)> {
        let first = self.parents.first();
        self.parents
            .iter()
            .skip(1)
            .filter_map(move |other| first.map(|first| (first, other)))
    }
}

impl TryFrom<&str> for Lineage {
    type Error = GitUnanswered;

    fn try_from(line: &str) -> Result<Self, Self::Error> {
        let mut named = line.split(' ').map(Commit::try_from);
        let commit = named
            .next()
            .ok_or_else(|| unrecognised(line.as_bytes()))??;
        let parents = named.collect::<Result<Vec<Commit>, NotACommit>>()?;
        Ok(Lineage { commit, parents })
    }
}

impl std::str::FromStr for Lineage {
    type Err = GitUnanswered;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        Self::try_from(line)
    }
}

fn never_fetching(repository: &Path, arguments: &[&str]) -> Command {
    let mut command = git_command();
    command
        .args(["--no-lazy-fetch", "-C"])
        .arg(repository)
        .args(arguments);
    command
}

pub(super) fn first_parent_history(repository: &Path) -> Result<Vec<Lineage>, GitUnanswered> {
    let arguments = ["rev-list", "--first-parent", "--parents", "HEAD"];
    let answered = ask(&mut never_fetching(repository, &arguments))?.required()?;
    answered.said()?.lines().map(Lineage::try_from).collect()
}

pub(super) fn references(repository: &Path) -> Result<BTreeMap<RefName, Vec<u8>>, GitUnanswered> {
    let arguments = ["for-each-ref", "--format=%(refname) %(objectname)"];
    let answered = ask(&mut never_fetching(repository, &arguments))?.required()?;
    answered
        .said()?
        .lines()
        .map(|line| {
            let (name, object) = line
                .split_once(' ')
                .ok_or_else(|| unrecognised(line.as_bytes()))?;
            Ok((RefName::try_from(name)?, object.as_bytes().to_vec()))
        })
        .collect()
}

pub(super) fn tracked(repository: &Path) -> Result<Option<Vec<u8>>, GitUnanswered> {
    let arguments = ["symbolic-ref", "--quiet", "HEAD"];
    let answered = ask(&mut never_fetching(repository, &arguments))?;
    if answered.status.code() == Some(NAMES_NOTHING) {
        return Ok(None);
    }
    let answered = answered.required()?;
    let Ok(head) = RefName::try_from(answered.said()?.trim()) else {
        return Ok(None);
    };
    if head.local_branch().is_none() {
        return Ok(None);
    }
    let arguments = [
        "for-each-ref",
        "--format=%(upstream:remotename) %(upstream)",
        head.as_str(),
    ];
    let answered = ask(&mut never_fetching(repository, &arguments))?.required()?;
    let upstream = match answered.said()?.trim().split_once(' ') {
        Some((remote, upstream)) if remote != THIS_REPOSITORY => RefName::try_from(upstream)?,
        Some(_) | None => return Ok(None),
    };
    let commit = resolution(repository, &Revision::Ref(upstream.clone()))?;
    Ok(commit.map(|commit| tracked_spelled(&head, &upstream, &commit)))
}

pub(super) fn resolution(
    repository: &Path,
    revision: &Revision,
) -> Result<Option<Commit>, GitUnanswered> {
    let peeled = format!("{revision}^{{commit}}");
    let arguments = ["rev-parse", "--verify", "--quiet", &peeled];
    commit_named(
        ask(&mut never_fetching(repository, &arguments))?,
        NAMES_NOTHING,
    )
}

pub(super) fn merge_base(
    repository: &Path,
    of: &Commit,
    and: &Commit,
) -> Result<Option<Commit>, GitUnanswered> {
    let answered = ask(&mut never_fetching(
        repository,
        &["merge-base", of.as_str(), and.as_str()],
    ))?;
    commit_named(answered, NO_MERGE_BASE)
}

fn commit_named(answered: Answered, for_none: i32) -> Result<Option<Commit>, GitUnanswered> {
    if answered.status.code() == Some(for_none) {
        return Ok(None);
    }
    let answered = answered.required()?;
    Ok(Some(Commit::try_from(answered.said()?.trim())?))
}

pub(super) fn listing(repository: &Path, commit: &Commit) -> Result<Answers, GitUnanswered> {
    let arguments = ["ls-tree", "-r", "-t", "-z", "--full-tree", commit.as_str()];
    let answered = ask(&mut never_fetching(repository, &arguments))?.required()?;
    records_in(&answered)
        .map(|record| {
            let at = record
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or_else(|| unrecognised(record))?;
            Ok((record[at + 1..].to_vec(), record[..at].to_vec()))
        })
        .collect()
}

pub(super) fn difference(
    repository: &Path,
    from: &Commit,
    to: &Commit,
) -> Result<Answers, GitUnanswered> {
    let arguments = [
        "diff-tree",
        "-r",
        "-z",
        "--raw",
        "--ignore-submodules=none",
        from.as_str(),
        to.as_str(),
    ];
    let answered = ask(&mut never_fetching(repository, &arguments))?.required()?;
    let mut records = records_in(&answered);
    let mut changes = Answers::new();
    while let Some(record) = records.next() {
        let path = records.next().ok_or_else(|| unrecognised(record))?;
        let status_at = record
            .iter()
            .rposition(|byte| *byte == b' ')
            .ok_or_else(|| unrecognised(record))?;
        let [b':', change @ ..] = &record[..status_at] else {
            return Err(unrecognised(record));
        };
        changes.insert(path.to_vec(), change.to_vec());
    }
    Ok(changes)
}

pub(super) fn blobs_listed(
    listing: &Answers,
) -> Result<BTreeMap<Vec<u8>, ObjectId>, GitUnanswered> {
    let mut blobs = BTreeMap::new();
    for (path, entry) in listing {
        let spelled = std::str::from_utf8(entry).map_err(|_| unrecognised(entry))?;
        let fields: Vec<&str> = spelled.split(' ').collect();
        if let [_, BLOB, blob] = fields.as_slice() {
            let blob = ObjectId::try_from(*blob).map_err(|_| unrecognised(entry))?;
            blobs.insert(path.clone(), blob);
        }
    }
    Ok(blobs)
}

pub(super) fn object_named(object: &[u8]) -> Result<Commit, GitUnanswered> {
    let spelled = std::str::from_utf8(object).map_err(|_| unrecognised(object))?;
    Ok(Commit::try_from(spelled)?)
}

pub(super) fn objects_listed(listing: &Answers) -> Result<BTreeSet<Commit>, GitUnanswered> {
    listing
        .values()
        .map(|entry| {
            let object = entry
                .rsplit(|byte| *byte == b' ')
                .next()
                .ok_or_else(|| unrecognised(entry))?;
            object_named(object)
        })
        .collect()
}

pub(super) fn kinds(
    repository: &Path,
    objects: BTreeSet<Commit>,
) -> Result<BTreeMap<Commit, Option<Vec<u8>>>, GitUnanswered> {
    let asked: String = objects.iter().map(|object| format!("{object}\n")).collect();
    let answered = ask_feeding(
        &mut never_fetching(
            repository,
            &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
        ),
        asked.as_bytes(),
    )?
    .required()?;
    let mut lines = answered.said()?.lines();
    objects
        .into_iter()
        .map(|object| {
            let line = lines
                .next()
                .ok_or_else(|| unrecognised(object.as_str().as_bytes()))?;
            let kind = line
                .strip_prefix(object.as_str())
                .and_then(|after| after.strip_prefix(' '))
                .ok_or_else(|| unrecognised(line.as_bytes()))?;
            let held = (kind != MISSING).then(|| kind.as_bytes().to_vec());
            Ok((object, held))
        })
        .collect()
}

pub(super) fn shallowness(repository: &Path) -> Result<Vec<u8>, GitUnanswered> {
    let arguments = ["rev-parse", "--is-shallow-repository"];
    let answered = ask(&mut never_fetching(repository, &arguments))?.required()?;
    Ok(answered.said()?.trim().as_bytes().to_vec())
}

pub(super) fn contents(
    repository: &Path,
    blobs: &BTreeMap<Vec<u8>, ObjectId>,
) -> Result<BTreeMap<Vec<u8>, Option<Vec<u8>>>, GitUnanswered> {
    if blobs.is_empty() {
        return Ok(BTreeMap::new());
    }
    let asked: String = blobs.values().map(|blob| format!("{blob}\n")).collect();
    let answered = ask_feeding(
        &mut never_fetching(repository, &["cat-file", "--batch"]),
        asked.as_bytes(),
    )?
    .required()?;
    let mut remaining = answered.stdout.as_slice();
    let mut contents = BTreeMap::new();
    for (path, blob) in blobs {
        let (content, after) = content_of(*blob, remaining)?;
        contents.insert(path.clone(), content.map(<[u8]>::to_vec));
        remaining = after;
    }
    Ok(contents)
}

fn content_of(blob: ObjectId, said: &[u8]) -> Result<(Option<&[u8]>, &[u8]), GitUnanswered> {
    let ends = said
        .iter()
        .position(|byte| *byte == b'\n')
        .ok_or_else(|| unrecognised(said))?;
    let header = &said[..ends];
    let starts = ends + 1;
    if header == format!("{blob} missing").as_bytes() {
        return Ok((None, &said[starts..]));
    }
    let length: usize = std::str::from_utf8(header)
        .map_err(|_| unrecognised(header))?
        .strip_prefix(&format!("{blob} {BLOB} "))
        .ok_or_else(|| unrecognised(header))?
        .parse()
        .map_err(|_| unrecognised(header))?;
    match said[starts..].split_at_checked(length) {
        Some((content, [b'\n', after @ ..])) => Ok((Some(content), after)),
        _ => Err(unrecognised(header)),
    }
}

fn records_in(answered: &Answered) -> impl Iterator<Item = &[u8]> {
    answered
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
}

fn unrecognised(record: &[u8]) -> GitUnanswered {
    GitUnanswered::Unrecognised {
        record: String::from_utf8_lossy(record).into_owned(),
    }
}
