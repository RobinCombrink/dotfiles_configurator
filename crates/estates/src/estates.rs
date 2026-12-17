use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use github_owner::Owner;
use machine_manifest_document::{
    EitherGeneration, EstateName, MANIFEST_DIRECTORY, MachineManifest, RepositoriesRoot,
};
use persisted_file::Unread;
use platform::Platform;

use crate::{
    Access, Account, Directory, EstateFile, Reach, Reached, Subject, access::answered,
    directory::at_or_beneath,
};

const ESTATES_DIRECTORY: &str = "estates";
const ESTATE_FILE: &str = "estate.json";

/// Each estate a machine carries, its owners and the account that reaches them, beneath the
/// machine's repositories root. An estate's root is derived from that root and its name.
///
/// ```
/// use std::path::PathBuf;
///
/// use estates::{Account, Directory, Estates, Reach, Read, ReadAnswer, Subject};
/// use github_owner::Owner;
/// use machine_manifest_document::{EstateName, RepositoriesRoot};
///
/// let root = if cfg!(windows) { r"C:\Repositories" } else { "/Repositories" };
/// let estates = Estates::beneath(RepositoriesRoot::try_from(PathBuf::from(root)).unwrap())
///     .with(
///         EstateName::try_from("work").unwrap(),
///         [Owner::try_from("sample-employer").unwrap()],
///         Account::try_from("Sample-Person").unwrap(),
///     )
///     .expect("one estate");
/// let elsewhere = Directory::try_from(std::env::temp_dir()).unwrap();
///
/// let ReadAnswer::As(reached) = estates.credential_for::<Read>(
///     Subject::Owner(Owner::try_from("Sample-Employer").unwrap()),
///     &elsewhere,
/// ) else {
///     panic!("an owner in an estate is reached as its account");
/// };
///
/// assert_eq!(reached.account().as_declared(), "Sample-Person");
/// assert_eq!(reached.reach(), &Reach::OwnersEstate(EstateName::try_from("work").unwrap()));
/// assert_eq!(estates.root_of(&EstateName::try_from("work").unwrap()),
///            Some(PathBuf::from(root).join("work")));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estates {
    repositories_root: RepositoriesRoot,
    platform: Platform,
    held: BTreeMap<EstateName, Estate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Estate {
    owners: BTreeSet<Owner>,
    account: Account,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EstatesRefused {
    #[error("the {0} estate is listed twice")]
    EstateListedTwice(EstateName),
    #[error("{owner} is listed twice in the {estate} estate")]
    OwnerListedTwice { owner: Owner, estate: EstateName },
    #[error(
        "{owner} is an owner in both the {first} and the {second} estate. An owner belongs to one \
         estate."
    )]
    OwnerInTwoEstates {
        owner: Owner,
        first: EstateName,
        second: EstateName,
    },
    #[error(
        "the roots of the {first} and the {second} estate are the same directory or one holds \
         the other, {} and {}",
        .first_root.display(),
        .second_root.display()
    )]
    RootsOverlap {
        first: EstateName,
        first_root: PathBuf,
        second: EstateName,
        second_root: PathBuf,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Unloaded {
    #[error("the machine manifest could not be read: {0}")]
    Manifest(Unread),
    #[error("the {estate} estate's estate.json could not be read: {unread}")]
    EstateFile { estate: EstateName, unread: Unread },
    #[error(transparent)]
    Refused(#[from] EstatesRefused),
}

impl Estates {
    pub fn beneath(repositories_root: RepositoriesRoot) -> Self {
        Self::beneath_on(repositories_root, Platform::this_machine())
    }

    pub(crate) fn beneath_on(repositories_root: RepositoriesRoot, platform: Platform) -> Self {
        Self {
            repositories_root,
            platform,
            held: BTreeMap::new(),
        }
    }

    pub fn load(home: &Path) -> Result<Self, Unloaded> {
        Self::load_on(home, Platform::this_machine())
    }

    pub(crate) fn load_on(home: &Path, platform: Platform) -> Result<Self, Unloaded> {
        let manifest: MachineManifest =
            persisted_file::read::<EitherGeneration>(MachineManifest::path_within(home))
                .map_err(Unloaded::Manifest)?
                .into();
        manifest.estates.into_iter().try_fold(
            Self::beneath_on(manifest.repositories_root, platform),
            |estates, estate| {
                let (owners, account) = EstateFile::read(estate_file_within(home, &estate))
                    .map_err(|unread| Unloaded::EstateFile {
                        estate: estate.clone(),
                        unread,
                    })?
                    .into_parts();
                Ok(estates.with(estate, owners, account)?)
            },
        )
    }

    pub fn with(
        mut self,
        estate: EstateName,
        owners: impl IntoIterator<Item = Owner>,
        account: Account,
    ) -> Result<Self, EstatesRefused> {
        if self.held.contains_key(&estate) {
            return Err(EstatesRefused::EstateListedTwice(estate));
        }
        let root = self.derived_root(&estate);
        if let Some(overlapping) = self.held.keys().find(|held| {
            let held_root = self.derived_root(held);
            at_or_beneath(&root, &held_root, self.platform)
                || at_or_beneath(&held_root, &root, self.platform)
        }) {
            return Err(EstatesRefused::RootsOverlap {
                first: overlapping.clone(),
                first_root: self.derived_root(overlapping),
                second: estate,
                second_root: root,
            });
        }
        let mut listed = BTreeSet::new();
        for owner in owners {
            if let Some(claimant) = self.estate_of(&owner) {
                return Err(EstatesRefused::OwnerInTwoEstates {
                    owner,
                    first: claimant.clone(),
                    second: estate,
                });
            }
            if listed.contains(&owner) {
                return Err(EstatesRefused::OwnerListedTwice { owner, estate });
            }
            listed.insert(owner);
        }
        self.held.insert(
            estate,
            Estate {
                owners: listed,
                account,
            },
        );
        Ok(self)
    }

    pub fn credential_for<A: Access>(&self, subject: Subject, directory: &Directory) -> A::Answer {
        let reached = self
            .by_owner(&subject)
            .or_else(|| self.by_directory(directory))
            .map(|(account, reach)| Reached::<A>::new(account.clone(), reach));
        answered(reached, subject)
    }

    fn by_owner(&self, subject: &Subject) -> Option<(&Account, Reach)> {
        let Subject::Owner(owner) = subject else {
            return None;
        };
        self.holding(owner)
            .map(|(estate, held)| (&held.account, Reach::OwnersEstate(estate.clone())))
    }

    fn by_directory(&self, directory: &Directory) -> Option<(&Account, Reach)> {
        self.held
            .iter()
            .find(|(estate, _)| {
                directory.is_at_or_beneath(&self.derived_root(estate), self.platform)
            })
            .map(|(estate, held)| (&held.account, Reach::DirectorysEstate(estate.clone())))
    }

    fn holding(&self, owner: &Owner) -> Option<(&EstateName, &Estate)> {
        self.held
            .iter()
            .find(|(_, held)| held.owners.contains(owner))
    }

    fn derived_root(&self, estate: &EstateName) -> PathBuf {
        self.repositories_root.estate_root(estate)
    }

    pub fn root_of(&self, estate: &EstateName) -> Option<PathBuf> {
        self.held
            .contains_key(estate)
            .then(|| self.derived_root(estate))
    }

    pub fn repositories_root(&self) -> &RepositoriesRoot {
        &self.repositories_root
    }

    pub fn estate_of(&self, owner: &Owner) -> Option<&EstateName> {
        self.holding(owner).map(|(estate, _)| estate)
    }

    pub fn owners_of(&self, estate: &EstateName) -> Option<&BTreeSet<Owner>> {
        self.held.get(estate).map(|held| &held.owners)
    }

    pub fn accounts(&self) -> impl Iterator<Item = (&EstateName, &Account)> {
        self.held
            .iter()
            .map(|(estate, held)| (estate, &held.account))
    }

    pub fn names(&self) -> impl Iterator<Item = &EstateName> {
        self.held.keys()
    }

    pub fn machines_owners(&self) -> impl Iterator<Item = &Owner> {
        self.held.values().flat_map(|held| &held.owners)
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

pub fn estates_directory_within(home: &Path) -> PathBuf {
    home.join(MANIFEST_DIRECTORY).join(ESTATES_DIRECTORY)
}

pub fn estate_file_within(home: &Path, estate: &EstateName) -> PathBuf {
    estates_directory_within(home)
        .join(estate.as_str())
        .join(ESTATE_FILE)
}

#[cfg(test)]
mod tests;
