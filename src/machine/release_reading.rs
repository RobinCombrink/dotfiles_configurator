use {
    crate::{
        configuration::{AssetPattern, GitHubRepository},
        version::Version,
    },
    estates::Account,
    reqwest::StatusCode,
    std::{fmt::Display, sync::Arc},
    url::Url,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: Url,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseReading {
    pub version: Version,
    pub assets: Vec<ReleaseAsset>,
}

pub fn without_a_release(
    repository: &GitHubRepository,
    refused_with: Option<StatusCode>,
    error: octocrab::Error,
) -> Result<Option<ReleaseReading>, ReleaseReadFailure> {
    match refused_with {
        Some(StatusCode::NOT_FOUND) => Ok(None),
        _ => Err(ReleaseReadFailure::Unasked {
            repository: repository.clone(),
            error: Arc::new(error),
        }),
    }
}

impl ReleaseReading {
    pub fn tagged(
        repository: &GitHubRepository,
        tag: String,
        assets: Vec<ReleaseAsset>,
    ) -> Result<Self, ReleaseReadFailure> {
        match Version::try_from(tag.as_str()) {
            Ok(version) => Ok(Self { version, assets }),
            Err(_) => Err(ReleaseReadFailure::TaggedAnUnreadableVersion {
                repository: repository.clone(),
                tag,
            }),
        }
    }

    pub fn asset_matching(&self, pattern: &AssetPattern) -> Result<&ReleaseAsset, NoMatchingAsset> {
        self.assets
            .iter()
            .find(|asset| pattern.matches(&asset.name))
            .ok_or_else(|| NoMatchingAsset {
                release: self.clone(),
                pattern: pattern.clone(),
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoMatchingAsset {
    pub release: ReleaseReading,
    pub pattern: AssetPattern,
}

impl Display for NoMatchingAsset {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "no asset of release {} matches {}. It carries {}",
            self.release.version,
            self.pattern,
            NamedAssets(&self.release.assets)
        )
    }
}

impl std::error::Error for NoMatchingAsset {}

struct NamedAssets<'assets>(&'assets [ReleaseAsset]);

impl Display for NamedAssets<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.is_empty() {
            true => formatter.write_str("no assets at all"),
            false => {
                let names: Vec<&str> = self.0.iter().map(|asset| asset.name.as_str()).collect();
                write!(formatter, "{}", names.join(", "))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum ReleaseReadFailure {
    ClientRefused {
        repository: GitHubRepository,
        account: Account,
        cause: String,
    },
    Unasked {
        repository: GitHubRepository,
        error: Arc<octocrab::Error>,
    },
    TaggedAnUnreadableVersion {
        repository: GitHubRepository,
        tag: String,
    },
}

impl Display for ReleaseReadFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReleaseReadFailure::ClientRefused {
                repository,
                account,
                cause,
            } => write!(
                formatter,
                "{account} could not be handed to a client reading the latest release of \
                 {repository}: {cause}"
            ),
            ReleaseReadFailure::Unasked { repository, error } => write!(
                formatter,
                "Could not read the latest release of {repository}: {error}"
            ),
            ReleaseReadFailure::TaggedAnUnreadableVersion { repository, tag } => write!(
                formatter,
                "the latest release of {repository} is tagged {tag:?}, which is not a version; a \
                 version starts with a digit"
            ),
        }
    }
}

impl std::error::Error for ReleaseReadFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReleaseReadFailure::Unasked { error, .. } => Some(error.as_ref()),
            ReleaseReadFailure::ClientRefused { .. }
            | ReleaseReadFailure::TaggedAnUnreadableVersion { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
