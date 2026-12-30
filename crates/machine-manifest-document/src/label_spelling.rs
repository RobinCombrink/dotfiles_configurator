macro_rules! spelled_as_serialized {
    ($label:ty) => {
        impl std::fmt::Display for $label {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                serde::Serialize::serialize(self, formatter)
            }
        }

        impl std::str::FromStr for $label {
            type Err = serde::de::value::Error;

            fn from_str(spelled: &str) -> Result<Self, Self::Err> {
                serde::Deserialize::deserialize(serde::de::IntoDeserializer::into_deserializer(
                    spelled,
                ))
            }
        }
    };
}

pub(crate) use spelled_as_serialized;
