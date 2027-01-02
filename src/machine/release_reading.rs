use {
    configuration::{AssetPattern, GitHubRepository, Version},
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

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{repository} has no release the account can see")]
pub struct NoReleaseSeen {
    pub repository: GitHubRepository,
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

#[derive(Debug, Clone, thiserror::Error)]
pub enum ReleaseReadFailure {
    #[error(
        "{account} could not be handed to a client reading the latest release of {repository}: \
         {cause}"
    )]
    ClientRefused {
        repository: GitHubRepository,
        account: Account,
        cause: String,
    },
    #[error("Could not read the latest release of {repository}: {error}")]
    Unasked {
        repository: GitHubRepository,
        #[source]
        error: Arc<octocrab::Error>,
    },
    #[error(
        "the latest release of {repository} is tagged {tag:?}, which is not a version; a version \
         starts with a digit"
    )]
    TaggedAnUnreadableVersion {
        repository: GitHubRepository,
        tag: String,
    },
}

#[cfg(test)]
mod tests;
