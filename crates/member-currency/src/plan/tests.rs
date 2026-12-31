use std::cell::RefCell;

use super::*;
use crate::{CopyDrift, Staleness};

pub(crate) fn commit(number: u8) -> Commit {
    format!("{number:040x}").parse().expect("a full commit")
}

pub(crate) fn content(number: u8) -> Fingerprint {
    Fingerprint {
        crate_subtree: format!("{number:040x}").parse().expect("a tree id"),
        workspace_bindings: BTreeMap::new(),
        lock_closure: std::iter::empty().collect(),
        pinned_packages: Vec::new(),
        dependency_subtrees: BTreeMap::new(),
    }
}

fn package(name: &str) -> PackageName {
    PackageName::try_from(name).expect("a package name")
}

fn binary(name: &str) -> BinaryName {
    BinaryName::try_from(name).expect("a binary name")
}

fn stamped<'desired>(
    desired: &'desired Fingerprint,
    stamps: &[(&str, Option<&Commit>)],
) -> StampedMember<'desired, String> {
    StampedMember {
        desired,
        binaries: stamps
            .iter()
            .map(|(name, stamp)| (binary(name), stamp.cloned().map(Stamp::Commit)))
            .collect(),
    }
}

#[test]
fn each_older_commit_is_read_once_and_the_tracked_one_never() {
    let (tracked, older) = (commit(1), commit(2));
    let desired = content(1);
    let names = ["alpha", "beta", "gamma", "delta"];
    let members = names
        .into_iter()
        .zip([Some(&older), Some(&older), Some(&tracked), None])
        .map(|(name, stamp)| (package(name), stamped(&desired, &[(name, stamp)])))
        .collect();
    let asked = RefCell::new(Vec::new());

    let copies = own_copies_of(&tracked, members, |commit| {
        asked.borrow_mut().push(commit.clone());
        Ok::<_, String>(names.map(|name| (package(name), content(1))).into())
    });

    assert_eq!(asked.into_inner(), [older]);
    assert_eq!(
        names.map(|name| &copies[&package(name)][&binary(name)]),
        [
            &OwnCopy::Current,
            &OwnCopy::Current,
            &OwnCopy::Current,
            &OwnCopy::Drifted(CopyDrift::Absent),
        ]
    );
}

#[test]
fn each_binary_of_a_member_is_judged_by_its_own_stamp() {
    let (tracked, older) = (commit(1), commit(2));
    let desired = content(1);
    let members = BTreeMap::from([(
        package("mining"),
        stamped(
            &desired,
            &[("reach", Some(&tracked)), ("sweep", Some(&older))],
        ),
    )]);

    let copies = own_copies_of(&tracked, members, |_| {
        Ok::<_, String>(BTreeMap::from([(package("mining"), content(2))]))
    });

    let mining = &copies[&package("mining")];
    assert_eq!(mining[&binary("reach")], OwnCopy::Current);
    assert!(
        matches!(
            mining[&binary("sweep")],
            OwnCopy::Drifted(CopyDrift::Stale(Staleness::ContentDiffers(_)))
        ),
        "{mining:?}"
    );
}

#[test]
fn a_failed_read_is_held_by_every_binary_built_from_that_commit_and_by_no_other() {
    let (tracked, unreadable, readable) = (commit(1), commit(2), commit(3));
    let desired = content(1);
    let members = [
        ("alpha", &unreadable),
        ("beta", &unreadable),
        ("gamma", &readable),
    ]
    .into_iter()
    .map(|(name, stamp)| (package(name), stamped(&desired, &[(name, Some(stamp))])))
    .collect();

    let copies = own_copies_of(&tracked, members, |commit| {
        if *commit == unreadable {
            return Err("the clone is gone");
        }
        Ok(BTreeMap::from([(package("gamma"), content(1))]))
    });

    let failed = OwnCopy::Drifted(CopyDrift::Stale(Staleness::UnreadableCommit {
        commit: unreadable,
        failure: "the clone is gone",
    }));
    assert_eq!(copies[&package("alpha")][&binary("alpha")], failed);
    assert_eq!(copies[&package("beta")][&binary("beta")], failed);
    assert_eq!(
        copies[&package("gamma")][&binary("gamma")],
        OwnCopy::Current
    );
}
