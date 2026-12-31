use std::collections::{BTreeMap, BTreeSet};

use cargo_names::{BinaryName, PackageName};
use cargo_workspace::Fingerprint;
use git_names::Commit;

use crate::{OwnCopy, Stamp, currency_of};

#[derive(Debug, Clone, PartialEq)]
pub struct StampedMember<'desired, F> {
    pub desired: &'desired Fingerprint,
    pub binaries: BTreeMap<BinaryName, Option<Stamp<F>>>,
}

pub fn own_copies_of<F, E: Clone>(
    tracked: &Commit,
    members: BTreeMap<PackageName, StampedMember<'_, F>>,
    read_at: impl Fn(&Commit) -> Result<BTreeMap<PackageName, Fingerprint>, E>,
) -> BTreeMap<PackageName, BTreeMap<BinaryName, OwnCopy<F, E>>> {
    let builds: BTreeMap<Commit, Result<BTreeMap<PackageName, Fingerprint>, E>> =
        older_commits_among(tracked, &members)
            .into_iter()
            .map(|commit| {
                let built = read_at(&commit);
                (commit, built)
            })
            .collect();

    members
        .into_iter()
        .map(|(name, StampedMember { desired, binaries })| {
            let copies = binaries
                .into_iter()
                .map(|(binary, stamp)| {
                    let copy = currency_of(stamp, tracked, desired, |commit| {
                        builds[commit]
                            .as_ref()
                            .map(|members| members.get(&name))
                            .map_err(E::clone)
                    });
                    (binary, copy)
                })
                .collect();
            (name, copies)
        })
        .collect()
}

fn older_commits_among<F>(
    tracked: &Commit,
    members: &BTreeMap<PackageName, StampedMember<'_, F>>,
) -> BTreeSet<Commit> {
    members
        .values()
        .flat_map(|member| member.binaries.values())
        .filter_map(|stamp| match stamp {
            Some(Stamp::Commit(commit)) if commit != tracked => Some(commit.clone()),
            Some(_) | None => None,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
