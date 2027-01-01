use {
    crate::{names::BuildProfile, resource::GitHubRepository},
    schemars::{JsonSchema, Schema, SchemaGenerator, json_schema},
    serde::{
        Deserialize, Deserializer, Serialize, Serializer,
        de::{MapAccess, Visitor, value::MapAccessDeserializer},
    },
    std::borrow::Cow,
};

#[derive(
    Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[serde(deny_unknown_fields)]
pub struct CargoWorkspace {
    pub repository: WorkspaceRepository,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<BuildProfile>,
}

impl From<GitHubRepository> for CargoWorkspace {
    fn from(repository: GitHubRepository) -> Self {
        Self {
            repository: WorkspaceRepository::GitHub(repository),
            profile: None,
        }
    }
}

// ADR 0051
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkspaceRepository {
    GitHub(GitHubRepository),
    ConfigurationSource,
}

const CONFIGURATION_SOURCE: &str = "configuration_source";

impl WorkspaceRepository {
    /// The GitHub repository this workspace is of, where the configuration declaring it was read
    /// from `read_from`, or `None` where it is a workspace of the checkout read instead.
    ///
    /// ```
    /// # use configuration::{GitHubRepository, RepositoryName, WorkspaceRepository};
    /// # use github_owner::Owner;
    /// let dotfiles = GitHubRepository {
    ///     owner: Owner::try_from("Alice").expect("an owner"),
    ///     repository: RepositoryName::from("dotfiles"),
    /// };
    /// let source = WorkspaceRepository::ConfigurationSource;
    ///
    /// assert_eq!(source.on_github(Some(&dotfiles)), Some(&dotfiles));
    /// assert_eq!(source.on_github(None), None);
    /// ```
    pub fn on_github<'repository>(
        &'repository self,
        read_from: Option<&'repository GitHubRepository>,
    ) -> Option<&'repository GitHubRepository> {
        match self {
            WorkspaceRepository::GitHub(repository) => Some(repository),
            WorkspaceRepository::ConfigurationSource => read_from,
        }
    }
}

impl Serialize for WorkspaceRepository {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            WorkspaceRepository::GitHub(repository) => repository.serialize(serializer),
            WorkspaceRepository::ConfigurationSource => {
                serializer.serialize_str(CONFIGURATION_SOURCE)
            }
        }
    }
}

impl<'de> Deserialize<'de> for WorkspaceRepository {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(OfEitherKind)
    }
}

struct OfEitherKind;

impl<'de> Visitor<'de> for OfEitherKind {
    type Value = WorkspaceRepository;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "a GitHub repository's owner and repository, or \"{CONFIGURATION_SOURCE}\""
        )
    }

    fn visit_str<E: serde::de::Error>(self, named: &str) -> Result<Self::Value, E> {
        match named {
            CONFIGURATION_SOURCE => Ok(WorkspaceRepository::ConfigurationSource),
            _ => Err(E::invalid_value(serde::de::Unexpected::Str(named), &self)),
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, fields: A) -> Result<Self::Value, A::Error> {
        GitHubRepository::deserialize(MapAccessDeserializer::new(fields))
            .map(WorkspaceRepository::GitHub)
    }
}

impl JsonSchema for WorkspaceRepository {
    fn schema_name() -> Cow<'static, str> {
        "WorkspaceRepository".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::WorkspaceRepository").into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "The repository the workspace is in: one on GitHub, or the one this \
                            configuration is itself read from.",
            "anyOf": [
                generator.subschema_for::<GitHubRepository>(),
                { "type": "string", "const": CONFIGURATION_SOURCE },
            ],
        })
    }
}

#[cfg(test)]
#[path = "workspace/tests.rs"]
mod tests;
