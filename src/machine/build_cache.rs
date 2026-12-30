use {
    crate::configuration::CrateName,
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

    pub fn staging_directory_in(&self, build_cache: &Path, crate_name: &CrateName) -> PathBuf {
        let mut staging = self.0.clone();
        staging.push(format!("-staging-{crate_name}"));
        build_cache.join(staging)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptBuilds {
    pub declared: BTreeSet<CloneName>,
}

impl KeptBuilds {
    pub fn directories_in(&self, build_cache: &Path) -> BTreeSet<PathBuf> {
        self.declared
            .iter()
            .flat_map(|name| {
                [
                    name.build_directory_in(build_cache),
                    name.source_directory_in(build_cache),
                ]
            })
            .collect()
    }
}
