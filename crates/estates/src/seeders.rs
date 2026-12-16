use std::path::PathBuf;

use github_owner::Owner;
use machine_manifest_document::{EstateName, RepositoriesRoot};
use seeding::{Seeding, letters};

use crate::Account;

pub(crate) fn owner(seeding: &mut Seeding) -> Owner {
    let spelled = letters(seeding, 9);
    seeding.accepted(Owner::try_from(format!("owner-{spelled}")))
}

pub(crate) fn account(seeding: &mut Seeding) -> Account {
    let spelled = letters(seeding, 9);
    seeding.accepted(Account::try_from(format!("Account-{spelled}")))
}

pub(crate) fn estate(seeding: &mut Seeding) -> EstateName {
    let spelled = letters(seeding, 8);
    seeding.accepted(EstateName::try_from(spelled))
}

pub(crate) fn rooted(seeding: &mut Seeding) -> PathBuf {
    let first = letters(seeding, 6);
    let second = letters(seeding, 6);
    std::path::absolute(PathBuf::from(std::path::MAIN_SEPARATOR_STR))
        .unwrap_or_else(|_| PathBuf::from(std::path::MAIN_SEPARATOR_STR))
        .join(first)
        .join(second)
}

pub(crate) fn repositories_root(seeding: &mut Seeding) -> RepositoriesRoot {
    let rooted = rooted(seeding);
    seeding.accepted(RepositoriesRoot::try_from(rooted))
}
