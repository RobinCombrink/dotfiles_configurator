use {
    crate::machine::workspace_reading::Revision,
    std::{
        collections::BTreeSet,
        ffi::{OsStr, OsString},
        path::{Path, PathBuf},
    },
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CloneName(OsString);

impl CloneName {
    pub fn of(clone_directory: &Path) -> Option<Self> {
        clone_directory
            .file_name()
            .map(|name| Self(name.to_owned()))
    }

    // ADR 0060
    pub fn build_directory_in(&self, build_cache: &Path) -> PathBuf {
        build_cache.join(&self.0)
    }

    // ADR 0060
    pub fn source_directory_in(&self, build_cache: &Path) -> PathBuf {
        let mut source = self.0.clone();
        source.push(OsStr::new("-source"));
        build_cache.join(source)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptBuilds {
    pub revisions: BTreeSet<Revision>,
    pub declared: BTreeSet<CloneName>,
}

impl KeptBuilds {
    pub fn directories_in(&self, build_cache: &Path) -> BTreeSet<PathBuf> {
        let of_revisions = self
            .revisions
            .iter()
            .map(|revision| revision.build_directory_in(build_cache));
        let of_declared = self.declared.iter().flat_map(|name| {
            [
                name.build_directory_in(build_cache),
                name.source_directory_in(build_cache),
            ]
        });
        of_revisions.chain(of_declared).collect()
    }
}
