use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use github_owner::Owner;
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
};

use crate::EstateName;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
enum EstatesRefused {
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
}

#[derive(Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct Estates(BTreeMap<EstateName, BTreeSet<Owner>>);

impl Estates {
    fn with(mut self, estate: EstateName, owners: Vec<Owner>) -> Result<Self, EstatesRefused> {
        if self.0.contains_key(&estate) {
            return Err(EstatesRefused::EstateListedTwice(estate));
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
        self.0.insert(estate, listed);
        Ok(self)
    }

    fn estate_of(&self, owner: &Owner) -> Option<&EstateName> {
        self.0
            .iter()
            .find(|(_, owners)| owners.contains(owner))
            .map(|(estate, _)| estate)
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &EstateName> {
        self.0.keys()
    }
}

impl<'de> Deserialize<'de> for Estates {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        deserializer
            .deserialize_map(EveryEstateInOrder)?
            .into_iter()
            .try_fold(Self::default(), |estates, (estate, declared)| {
                estates.with(estate, declared.owners)
            })
            .map_err(serde::de::Error::custom)
    }
}

struct EveryEstateInOrder;

impl<'de> Visitor<'de> for EveryEstateInOrder {
    type Value = Vec<(EstateName, DeclaredEstate)>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object naming each estate with its owners and its account")
    }

    fn visit_map<Entries: MapAccess<'de>>(
        self,
        mut entries: Entries,
    ) -> Result<Self::Value, Entries::Error> {
        let mut declared = Vec::new();
        while let Some(entry) = entries.next_entry::<EstateName, DeclaredEstate>()? {
            declared.push(entry);
        }
        Ok(declared)
    }
}

struct DeclaredEstate {
    owners: Vec<Owner>,
}

const OWNERS_FIELD: &str = "owners";
const ACCOUNT_FIELD: &str = "account";

impl<'de> Deserialize<'de> for DeclaredEstate {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        deserializer.deserialize_any(OneEstate)
    }
}

struct OneEstate;

impl<'de> Visitor<'de> for OneEstate {
    type Value = DeclaredEstate;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object listing the estate's owners and naming its account")
    }

    fn visit_seq<Elements: SeqAccess<'de>>(
        self,
        mut elements: Elements,
    ) -> Result<Self::Value, Elements::Error> {
        while elements.next_element::<IgnoredAny>()?.is_some() {}
        Err(serde::de::Error::custom(
            "the estate is a bare list of owners, the shape written before each estate named its \
             account",
        ))
    }

    fn visit_map<Fields: MapAccess<'de>>(
        self,
        mut fields: Fields,
    ) -> Result<Self::Value, Fields::Error> {
        let mut owners = None;
        let mut account: Option<Owner> = None;
        while let Some(field) = fields.next_key::<String>()? {
            match field.as_str() {
                OWNERS_FIELD if owners.is_some() => {
                    return Err(serde::de::Error::duplicate_field(OWNERS_FIELD));
                }
                OWNERS_FIELD => owners = Some(fields.next_value::<Vec<Owner>>()?),
                ACCOUNT_FIELD if account.is_some() => {
                    return Err(serde::de::Error::duplicate_field(ACCOUNT_FIELD));
                }
                ACCOUNT_FIELD => account = Some(fields.next_value()?),
                _ => {
                    fields.next_value::<IgnoredAny>()?;
                }
            }
        }
        if account.is_none() {
            return Err(serde::de::Error::missing_field(ACCOUNT_FIELD));
        }
        Ok(DeclaredEstate {
            owners: owners.ok_or_else(|| serde::de::Error::missing_field(OWNERS_FIELD))?,
        })
    }
}

#[cfg(test)]
mod tests;
