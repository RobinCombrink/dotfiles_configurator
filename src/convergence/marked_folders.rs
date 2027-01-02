use {
    crate::{
        convergence::{
            SourceReadings,
            attribution::Decided,
            withdrawal::{UndecidedRemoval, Withdrawal, undeclared_links},
        },
        desired_state::{DesiredState, ResolvedResource},
        machine::{FileReadFailure, ReadMachine},
    },
    configuration::Resource,
    std::{
        collections::{BTreeMap, BTreeSet},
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

    fn hold(&self, target: &Path) -> bool {
        target != self.source_directory && target.starts_with(&self.source_directory)
    }

    fn judge(&self, link_directory: &Path, unlink: &Withdrawal) -> bool {
        match unlink {
            Withdrawal::Unlink {
                link_path, target, ..
            }
            | Withdrawal::UnlinkUnmarked {
                link_path, target, ..
            } => link_path.parent() == Some(link_directory) && self.hold(target),
            Withdrawal::Remove { .. } | Withdrawal::Untrack { .. } => false,
        }
    }

    fn unlink_of(
        &self,
        link_path: PathBuf,
        target: PathBuf,
        files_root: &Path,
        machine: &impl ReadMachine,
    ) -> Result<Option<Withdrawal>, FileReadFailure> {
        if !self.hold(&target) {
            return Ok(None);
        }
        Ok(match self.standing_of(&target, machine)? {
            Standing::Gone => Some(Withdrawal::Unlink {
                link_path,
                target,
                repository: files_root.to_path_buf(),
            }),
            Standing::Unmarked => Some(Withdrawal::UnlinkUnmarked {
                link_path,
                target,
                marker: self.marker.clone(),
            }),
            Standing::Marked | Standing::NotAFolder => None,
        })
    }
}

// ADR 0063
pub fn judged_by_marker(
    mut decided: Decided,
    desired_state: &DesiredState,
    every_link: &[PathBuf],
    readings: &SourceReadings,
    machine: &impl ReadMachine,
) -> Decided {
    let mut unread: BTreeMap<PathBuf, FileReadFailure> = BTreeMap::new();
    for resource in &desired_state.resources {
        let Resource::DirectoryLinks(links) = resource.declared() else {
            continue;
        };
        let (Some(folders), Some(files_root)) =
            (MarkedFolders::linked_by(resource), resource.files_root())
        else {
            continue;
        };
        let link_directory = machine.resolve_against_home(&links.link_directory);

        decided
            .withdrawals
            .retain(|unlink| !folders.judge(&link_directory, unlink));
        if readings.folders_linked_by(resource).is_err() {
            continue;
        }
        let undeclared = undeclared_links(&BTreeSet::from([link_directory]), every_link, machine);
        unread.extend(by_path(undeclared.unread));
        for (link_path, target) in undeclared.links {
            match folders.unlink_of(link_path, target, files_root, machine) {
                Ok(unlink) => decided.withdrawals.extend(unlink),
                Err(failure) => unread.extend(by_path([failure])),
            }
        }
    }

    for undecided in &decided.undecided {
        if let UndecidedRemoval::LinksUnread(failure) = undecided {
            unread.remove(&failure.path);
        }
    }
    decided
        .undecided
        .extend(unread.into_values().map(UndecidedRemoval::LinksUnread));
    decided.withdrawals.sort();
    decided.withdrawals.dedup();
    decided
}

fn by_path(
    failures: impl IntoIterator<Item = FileReadFailure>,
) -> impl Iterator<Item = (PathBuf, FileReadFailure)> {
    failures
        .into_iter()
        .map(|failure| (failure.path.clone(), failure))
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
