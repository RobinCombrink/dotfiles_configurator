use std::collections::BTreeSet;

use cargo_names::PackageName;

use crate::MemberDirectory;
use crate::member::{DependencyKind, Member};

mod sealed {
    pub trait Sealed {}
}

pub trait Kind: sealed::Sealed {
    #[doc(hidden)]
    fn follows_from_the_member(kind: DependencyKind) -> bool;

    #[doc(hidden)]
    fn admitted_by_lock_entry(member: &Member) -> Option<BTreeSet<PackageName>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Build {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {}

impl sealed::Sealed for Build {}

impl sealed::Sealed for Test {}

impl Kind for Build {
    fn follows_from_the_member(kind: DependencyKind) -> bool {
        builds_with(kind)
    }

    fn admitted_by_lock_entry(member: &Member) -> Option<BTreeSet<PackageName>> {
        Some(
            member
                .dependencies()
                .iter()
                .filter(|dependency| builds_with(dependency.kind()))
                .map(|dependency| dependency.package().clone())
                .collect(),
        )
    }
}

impl Kind for Test {
    fn follows_from_the_member(_: DependencyKind) -> bool {
        true
    }

    fn admitted_by_lock_entry(_: &Member) -> Option<BTreeSet<PackageName>> {
        None
    }
}

pub(crate) fn builds_with(kind: DependencyKind) -> bool {
    match kind {
        DependencyKind::Normal | DependencyKind::Build => true,
        DependencyKind::Development => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reached<'workspace> {
    Member(&'workspace Member),
    Outside(MemberDirectory),
}

impl Reached<'_> {
    pub fn directory(&self) -> &MemberDirectory {
        match self {
            Reached::Member(member) => member.directory(),
            Reached::Outside(directory) => directory,
        }
    }
}
