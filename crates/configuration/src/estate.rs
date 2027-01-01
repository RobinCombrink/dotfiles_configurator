use {
    crate::{
        Configuration,
        names::ConfigurationName,
        resource::{GitHubRepository, LinkSource, Symlink},
    },
    estates::{EstateFile, Estates, EstatesRefused, Misfit},
    github_owner::Owner,
    machine_manifest_document::{EstateName, MANIFEST_DIRECTORY, RepositoriesRoot},
    schemars::JsonSchema,
    serde::{Deserialize, Serialize},
    std::{
        collections::BTreeMap,
        fmt::Display,
        path::{Component, Path, PathBuf},
    },
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[schemars(description = "The estate this configuration governs.")]
#[serde(deny_unknown_fields)]
pub struct EstateDeclaration {
    pub name: EstateName,
    #[schemars(
        description = "Path within the dotfiles repository of the folder holding the estate's \
                       estate.json, linked at .dotconfig/estates/<name>."
    )]
    #[schemars(with = "String")]
    pub folder: WithinTheRepository,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "PathBuf", into = "String")]
pub struct WithinTheRepository(PathBuf);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutsideTheRepository {
    Rooted(PathBuf),
    Climbing(PathBuf),
}

impl Display for OutsideTheRepository {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutsideTheRepository::Rooted(path) => write!(
                formatter,
                "{} is rooted, and a path within a repository is named relative to the root of \
                 that repository",
                path.display()
            ),
            OutsideTheRepository::Climbing(path) => write!(
                formatter,
                "{} climbs out through `..`, and a path within a repository stays inside that \
                 repository",
                path.display()
            ),
        }
    }
}

impl std::error::Error for OutsideTheRepository {}

impl TryFrom<PathBuf> for WithinTheRepository {
    type Error = OutsideTheRepository;

    fn try_from(path: PathBuf) -> Result<Self, Self::Error> {
        let mut segments = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Normal(segment) => segments.push(segment),
                Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir => {
                    return Err(OutsideTheRepository::Rooted(path));
                }
                Component::ParentDir => return Err(OutsideTheRepository::Climbing(path)),
            }
        }
        Ok(Self(segments))
    }
}

impl From<WithinTheRepository> for String {
    fn from(within: WithinTheRepository) -> Self {
        within.to_string()
    }
}

impl Display for WithinTheRepository {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let segments: Vec<_> = self
            .0
            .iter()
            .map(|segment| segment.to_string_lossy())
            .collect();
        formatter.write_str(&segments.join("/"))
    }
}

impl WithinTheRepository {
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, segment: &str) -> Self {
        Self(self.0.join(segment))
    }
}

const ESTATES_DIRECTORY: &str = "estates";

impl EstateDeclaration {
    pub fn link_path_of(name: &EstateName) -> PathBuf {
        Path::new(MANIFEST_DIRECTORY)
            .join(ESTATES_DIRECTORY)
            .join(name.as_str())
    }

    pub fn link(&self) -> Symlink {
        Symlink {
            source: LinkSource::DotfilesRepository(self.folder.as_path().to_path_buf()),
            link_path: Self::link_path_of(&self.name),
        }
    }

    pub fn file_within_the_repository(&self) -> WithinTheRepository {
        self.folder.join(ESTATE_FILE)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstateConflict {
    DeclaredTwice {
        estate: EstateName,
        first: ConfigurationName,
        second: ConfigurationName,
    },
    OwnerNotKeyed {
        configuration: ConfigurationName,
        owner: Owner,
        file: EstateFileName,
    },
    Refused(EstatesRefused),
}

impl Display for EstateConflict {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EstateConflict::DeclaredTwice {
                estate,
                first,
                second,
            } => write!(
                formatter,
                "The estate {estate} is declared by both {first} and {second}. Each estate is \
                 declared by one configuration."
            ),
            EstateConflict::OwnerNotKeyed {
                configuration,
                owner,
                file,
            } => write!(
                formatter,
                "{configuration} builds a workspace of {owner}, and {file} does not key {owner} in \
                 its `owners` object. The owners of a configuration's workspaces are owners of the \
                 estate it declares."
            ),
            EstateConflict::Refused(refused) => Display::fmt(refused, formatter),
        }
    }
}

impl std::error::Error for EstateConflict {}

pub const ESTATE_FILE: &str = "estate.json";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct EstateFileName(String);

impl From<&Path> for EstateFileName {
    fn from(path: &Path) -> Self {
        Self(path.components().collect::<PathBuf>().display().to_string())
    }
}

impl From<String> for EstateFileName {
    fn from(named: String) -> Self {
        Self(named)
    }
}

impl Display for EstateFileName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstateFileFault(Misfit);

impl Display for EstateFileFault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "at field `{}`: {}", self.0.field, self.0.cause)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstateFileRefused {
    pub file: EstateFileName,
    pub fault: EstateFileFault,
}

impl Display for EstateFileRefused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} cannot be read as an estate's owners and account, {}",
            self.file, self.fault
        )
    }
}

impl std::error::Error for EstateFileRefused {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadEstate {
    pub name: EstateName,
    pub file: EstateFileName,
    pub declares: EstateFile,
}

impl ReadEstate {
    pub fn decoded(
        name: EstateName,
        file: EstateFileName,
        contents: &str,
    ) -> Result<Self, EstateFileRefused> {
        match EstateFile::decoded(contents) {
            Ok(declares) => Ok(Self {
                name,
                file,
                declares,
            }),
            Err(misfit) => Err(EstateFileRefused {
                file,
                fault: EstateFileFault(misfit),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReadConfiguration<'read> {
    pub name: &'read ConfigurationName,
    pub configuration: &'read Configuration,
    pub read_from: Option<&'read GitHubRepository>,
    pub estate: Option<&'read ReadEstate>,
}

impl<'read> ReadConfiguration<'read> {
    // ADR 0051
    fn owners_its_estate_keys(&self) -> impl Iterator<Item = &'read Owner> {
        let read_from = self.read_from;
        self.configuration
            .workspaces
            .iter()
            .filter_map(move |workspace| workspace.repository.on_github(read_from))
            .map(|repository| &repository.owner)
    }
}

pub fn resolve_estates<'read>(
    repositories_root: &RepositoriesRoot,
    configurations: impl IntoIterator<Item = ReadConfiguration<'read>>,
) -> Result<Estates, EstateConflict> {
    let mut declared_by: BTreeMap<EstateName, &ConfigurationName> = BTreeMap::new();
    let mut estates = Estates::beneath(repositories_root.clone());

    for read in configurations {
        let ReadConfiguration { name, estate, .. } = read;
        let Some(estate) = estate else {
            continue;
        };
        if let Some(first) = declared_by.insert(estate.name.clone(), name) {
            return Err(EstateConflict::DeclaredTwice {
                estate: estate.name.clone(),
                first: first.clone(),
                second: name.clone(),
            });
        }

        if let Some(owner) = read
            .owners_its_estate_keys()
            .find(|owner| !estate.declares.owners().contains(owner))
        {
            return Err(EstateConflict::OwnerNotKeyed {
                configuration: name.clone(),
                owner: owner.clone(),
                file: estate.file.clone(),
            });
        }

        let (owners, account) = estate.declares.clone().into_parts();
        estates = estates
            .with(estate.name.clone(), owners, account)
            .map_err(EstateConflict::Refused)?;
    }

    Ok(estates)
}

#[cfg(test)]
#[path = "estate/tests.rs"]
mod tests;
