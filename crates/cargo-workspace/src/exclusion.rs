use crate::MemberDirectory;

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

pub(crate) fn strings_in<'table>(table: &'table toml::Table, key: &str) -> Vec<&'table str> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect()
}
