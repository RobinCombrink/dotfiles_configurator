use {
    crate::{
        desired_state::ResolvedResource,
        machine::{FileReadFailure, ReadMachine},
    },
    configuration::Resource,
    std::{
        collections::BTreeSet,
        io::{self, ErrorKind},
        path::{Path, PathBuf},
    },
};

// ADR 0063
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MarkedFolders {
    pub source_directory: PathBuf,
    pub marker: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Marked,
    Unmarked,
    NotAFolder,
    Gone,
}

impl MarkedFolders {
    pub fn linked_by(resource: &ResolvedResource) -> Option<Self> {
        let Resource::DirectoryLinks(links) = resource.declared() else {
            return None;
        };
        Some(Self {
            source_directory: resource
                .files_root()?
                .join(links.source_directory.as_path()),
            marker: links.marker.as_path().to_path_buf(),
        })
    }

    pub fn names(&self, machine: &impl ReadMachine) -> Result<BTreeSet<PathBuf>, FileReadFailure> {
        if !machine.path_exists(&self.source_directory) {
            return Err(FileReadFailure::of(
                &self.source_directory,
                io::Error::from(ErrorKind::NotFound),
            ));
        }
        let mut names = BTreeSet::new();
        for entry in machine.directory_entries(&self.source_directory)? {
            if self.standing_of(&entry, machine)? == Standing::Marked {
                names.extend(entry.file_name().map(PathBuf::from));
            }
        }
        Ok(names)
    }

    pub fn standing_of(
        &self,
        target: &Path,
        machine: &impl ReadMachine,
    ) -> Result<Standing, FileReadFailure> {
        let is_a_folder = listed(target, machine)?.is_some();
        if !machine.path_exists(target) {
            return Ok(Standing::Gone);
        }
        if !is_a_folder {
            return Ok(Standing::NotAFolder);
        }

        let marker = target.join(&self.marker);
        let beside_the_marker = match marker.parent() {
            Some(directory) => listed(directory, machine)?.unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(match beside_the_marker.contains(&marker) {
            true => Standing::Marked,
            false => Standing::Unmarked,
        })
    }
}

fn listed(
    directory: &Path,
    machine: &impl ReadMachine,
) -> Result<Option<Vec<PathBuf>>, FileReadFailure> {
    match machine.directory_entries(directory) {
        Ok(entries) => Ok(Some(entries)),
        Err(failure) => match failure.error.kind() {
            ErrorKind::NotADirectory => Ok(None),
            _ => Err(failure),
        },
    }
}
