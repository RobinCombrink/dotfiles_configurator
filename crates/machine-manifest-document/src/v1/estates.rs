use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use github_owner::{NotAnOwner, Owner};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
};

use crate::EstateName;

/// ```
/// use machine_manifest_document::v1::Account;
///
/// let account = Account::try_from("Robin-Combrink").expect("an account");
///
/// assert_eq!(account.as_declared(), "Robin-Combrink");
/// assert_eq!(account, Account::try_from("robin-combrink").expect("an account"));
/// assert!(Account::try_from("Robin Combrink").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct Account(Owner);

impl TryFrom<String> for Account {
    type Error = NotAnOwner;

    fn try_from(login: String) -> Result<Self, Self::Error> {
        Owner::try_from(login).map(Self)
    }
}

impl TryFrom<&str> for Account {
    type Error = NotAnOwner;

    fn try_from(login: &str) -> Result<Self, Self::Error> {
        Self::try_from(login.to_owned())
    }
}

impl std::str::FromStr for Account {
    type Err = NotAnOwner;

    fn from_str(login: &str) -> Result<Self, Self::Err> {
        Self::try_from(login)
    }
}

impl Account {
    pub fn as_declared(&self) -> &str {
        self.0.as_declared()
    }
}

impl fmt::Display for Account {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

impl Serialize for Account {
    fn serialize<Output: Serializer>(
        &self,
        serializer: Output,
    ) -> Result<Output::Ok, Output::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Account {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        Owner::deserialize(deserializer).map(Self)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for Account {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Account".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::Account").into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": format!("^{}$", github_owner::OWNER_PATTERN),
            "description": "The GitHub account an estate's owners are reached as on every \
                            machine holding the estate, spelled as GitHub spells the login. It \
                            need not be one of the owners.",
        })
    }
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
}

/// ```
/// use github_owner::Owner;
/// use machine_manifest_document::{EstateName, v1::{Account, Estates}};
///
/// let owner = |spelled: &str| Owner::try_from(spelled).expect("an owner");
/// let account = Account::try_from("Robin-Combrink").expect("an account");
/// let estates = Estates::default()
///     .with(
///         EstateName::try_from("work").expect("an estate name"),
///         [owner("sample-employer")],
///         account.clone(),
///     )
///     .expect("one estate claims sample-employer");
///
/// assert_eq!(estates.estate_of(&owner("Sample-Employer")).map(EstateName::as_str), Some("work"));
/// assert_eq!(estates.account_of(&owner("Sample-Employer")), Some(&account));
/// assert!(
///     estates
///         .with(
///             EstateName::try_from("personal").expect("an estate name"),
///             [owner("sample-employer")],
///             account,
///         )
///         .is_err()
/// );
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Estates(BTreeMap<EstateName, Estate>);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Estate {
    owners: BTreeSet<Owner>,
    account: Account,
}

impl Estates {
    pub fn with(
        mut self,
        estate: EstateName,
        owners: impl IntoIterator<Item = Owner>,
        account: Account,
    ) -> Result<Self, EstatesRefused> {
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
        self.0.insert(
            estate,
            Estate {
                owners: listed,
                account,
            },
        );
        Ok(self)
    }

    fn holding(&self, owner: &Owner) -> Option<(&EstateName, &Estate)> {
        self.0.iter().find(|(_, held)| held.owners.contains(owner))
    }

    pub fn estate_of(&self, owner: &Owner) -> Option<&EstateName> {
        self.holding(owner).map(|(estate, _)| estate)
    }

    pub fn account_of(&self, owner: &Owner) -> Option<&Account> {
        self.holding(owner).map(|(_, held)| &held.account)
    }

    pub fn owners_of(&self, estate: &EstateName) -> Option<&BTreeSet<Owner>> {
        self.0.get(estate).map(|held| &held.owners)
    }

    pub fn names(&self) -> impl Iterator<Item = &EstateName> {
        self.0.keys()
    }

    pub fn machines_owners(&self) -> impl Iterator<Item = &Owner> {
        self.0.values().flat_map(|held| &held.owners)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for Estates {
    fn serialize<Output: Serializer>(
        &self,
        serializer: Output,
    ) -> Result<Output::Ok, Output::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Estates {
    fn deserialize<Input: Deserializer<'de>>(deserializer: Input) -> Result<Self, Input::Error> {
        deserializer
            .deserialize_map(EveryEstateInOrder)?
            .into_iter()
            .try_fold(Self::default(), |estates, (estate, declared)| {
                estates.with(estate, declared.owners, declared.account)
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
    account: Account,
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
        let mut account = None;
        while let Some(field) = fields.next_key::<String>()? {
            match field.as_str() {
                OWNERS_FIELD if owners.is_some() => {
                    return Err(serde::de::Error::duplicate_field(OWNERS_FIELD));
                }
                OWNERS_FIELD => owners = Some(fields.next_value::<Vec<Owner>>()?),
                ACCOUNT_FIELD if account.is_some() => {
                    return Err(serde::de::Error::duplicate_field(ACCOUNT_FIELD));
                }
                ACCOUNT_FIELD => account = Some(fields.next_value::<Account>()?),
                _ => {
                    fields.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(DeclaredEstate {
            owners: owners.ok_or_else(|| serde::de::Error::missing_field(OWNERS_FIELD))?,
            account: account.ok_or_else(|| serde::de::Error::missing_field(ACCOUNT_FIELD))?,
        })
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for Estates {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Estates".into()
    }

    fn schema_id() -> std::borrow::Cow<'static, str> {
        concat!(module_path!(), "::Estates").into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let estate_name = generator.subschema_for::<EstateName>();
        let owner = generator.subschema_for::<Owner>();
        let account = generator.subschema_for::<Account>();
        schemars::json_schema!({
            "type": "object",
            "description": "Each estate on this machine, the owners it groups and the account it \
                            acts as. An estate is named once, lists an owner once, and an owner \
                            belongs to one estate.",
            "propertyNames": estate_name,
            "additionalProperties": {
                "type": "object",
                "properties": {
                    OWNERS_FIELD: {
                        "type": "array",
                        "uniqueItems": true,
                        "items": owner,
                    },
                    ACCOUNT_FIELD: account,
                },
                "required": [OWNERS_FIELD, ACCOUNT_FIELD],
            },
        })
    }
}

#[cfg(test)]
mod tests;
