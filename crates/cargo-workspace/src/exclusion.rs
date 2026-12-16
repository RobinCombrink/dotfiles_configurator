use crate::MemberDirectory;
use crate::refusal::{LoadRefusal, UnsupportedLayout};

pub(crate) struct Exclusion {
    excluded: Vec<MemberDirectory>,
    listed: Vec<MemberDirectory>,
}

impl Exclusion {
    pub(crate) fn of(workspace: &toml::Table) -> Self {
        let directories = |key: &str| -> Vec<MemberDirectory> {
            strings_in(workspace, key)
                .into_iter()
                .filter_map(|entry| MemberDirectory::root().joined(entry))
                .collect()
        };
        Self {
            excluded: directories("exclude"),
            listed: directories("members"),
        }
    }

    pub(crate) fn excludes(&self, directory: &MemberDirectory) -> bool {
        let held = |entries: &[MemberDirectory]| {
            entries
                .iter()
                .any(|entry| entry.contains(directory.as_str()))
        };
        held(&self.excluded) && !held(&self.listed)
    }
}

pub(crate) enum Placement {
    Holds,
    PassesOver,
}

pub(crate) fn placement(
    table: &toml::Table,
    relative: impl FnOnce() -> Result<MemberDirectory, LoadRefusal>,
    manifest: &str,
) -> Result<Placement, LoadRefusal> {
    names_no_workspace(table, manifest)?;
    let Some(workspace) = table.get("workspace").and_then(toml::Value::as_table) else {
        return Ok(Placement::PassesOver);
    };
    match Exclusion::of(workspace).excludes(&relative()?) {
        true => Ok(Placement::PassesOver),
        false => Ok(Placement::Holds),
    }
}

pub(crate) fn names_no_workspace(table: &toml::Table, manifest: &str) -> Result<(), LoadRefusal> {
    match table
        .get("package")
        .and_then(|package| package.get("workspace"))
    {
        Some(_) => Err(LoadRefusal::LayoutUnsupported {
            manifest: manifest.to_owned(),
            layout: UnsupportedLayout::NamedWorkspace,
        }),
        None => Ok(()),
    }
}

pub(crate) fn strings_in<'table>(table: &'table toml::Table, key: &str) -> Vec<&'table str> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect()
}
