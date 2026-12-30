use {
    super::{
        Configuration,
        estate::EstateDeclaration,
        generation::{BUILD_GENERATION, Generation},
        resource::Resource,
        selector::Selector,
        workspace::CargoWorkspace,
    },
    crate::configuration::DeclaredNotice,
    anyhow::{Context as _, Result, ensure},
    machine_manifest_document::SlotsPerBank,
    serde::Deserialize,
    serde_json::{Value, ser::PrettyFormatter},
    std::{
        fmt::Display,
        path::{Path, PathBuf},
    },
};

// ADR 0026
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutgoingConfiguration {
    version: Generation,
    applies_to: Selector,
    #[serde(default)]
    estate: Option<EstateDeclaration>,
    #[serde(default)]
    slots_per_bank: Option<SlotsPerBank>,
    #[serde(default)]
    workspaces: Vec<CargoWorkspace>,
    #[serde(default)]
    resources: Vec<Resource>,
    #[serde(default)]
    notices: Vec<DeclaredNotice>,
}

fn without_retired_keys(mut document: Value) -> Value {
    if let Some(configuration) = document.as_object_mut() {
        configuration.remove("github_account");
    }

    let resources = document.get_mut("resources").and_then(Value::as_array_mut);
    for resource in resources
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        if resource.get("kind").and_then(Value::as_str) == Some("repository") {
            resource.remove("branch");
        }
    }
    document
}

impl OutgoingConfiguration {
    pub fn read(document: Value) -> Result<Self, serde_path_to_error::Error<serde_json::Error>> {
        serde_path_to_error::deserialize(without_retired_keys(document))
    }

    pub fn migrated(self) -> (Configuration, Generation) {
        (
            Configuration {
                version: BUILD_GENERATION,
                applies_to: self.applies_to,
                estate: self.estate,
                slots_per_bank: self.slots_per_bank,
                workspaces: self.workspaces,
                resources: self.resources,
                notices: self.notices,
            },
            self.version,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    path: PathBuf,
    read: String,
    rewritten: String,
    from: Generation,
}

impl Migration {
    pub fn of(
        path: &Path,
        read: String,
        configuration: &Configuration,
        from: Generation,
    ) -> Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
            read,
            rewritten: as_written(configuration)?,
            from,
        })
    }

    pub fn over(&self, held: &str) -> Result<&str> {
        ensure!(
            held == self.read,
            "{} was edited after this run read it, so it was not rewritten; run again to migrate \
             the edited file",
            self.path.display()
        );
        Ok(self.contents())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn contents(&self) -> &str {
        &self.rewritten
    }
}

impl Display for Migration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} from generation {} to generation {BUILD_GENERATION}",
            self.path.display(),
            self.from
        )
    }
}

fn as_written(configuration: &Configuration) -> Result<String> {
    let mut written = Vec::new();
    let mut serializer =
        serde_json::Serializer::with_formatter(&mut written, PrettyFormatter::with_indent(b"    "));
    serde::Serialize::serialize(configuration, &mut serializer)
        .context("Could not write the migrated configuration")?;
    written.push(b'\n');

    String::from_utf8(written).context("The migrated configuration is not valid UTF-8")
}
