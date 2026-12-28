use std::fmt;

use github_owner::{NotAnOwner, Owner};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// ```
/// use estates::Account;
///
/// let account = Account::try_from("Sample-Person").expect("an account");
///
/// assert_eq!(account.as_declared(), "Sample-Person");
/// assert_eq!(account, Account::try_from("sample-person").expect("an account"));
/// assert!(Account::try_from("Sample Person").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
