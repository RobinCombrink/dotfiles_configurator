use {
    crate::{
        configuration::{
            ArchiveEntry, AssetPattern, GitHubRepository, ReleasedBinary, RepositoryName,
            VersionWord,
        },
        machine::{
            ReadMachine,
            release_reading::{ReleaseReadFailure, ReleaseReading},
        },
        version::Version,
    },
    github_owner::Owner,
    std::num::NonZeroUsize,
};

// ADR 0019
pub const RELEASE_OWNER: &str = "RobinCombrink";

const RELEASE_ASSET: &str = concat!(env!("CARGO_PKG_NAME"), "-windows-x86_64.zip");

const RELEASED_BINARY: &str = concat!(env!("CARGO_PKG_NAME"), ".exe");

const VERSION_WORD: usize = 2;

pub fn own_release_asset_name() -> &'static str {
    RELEASE_ASSET
}

pub fn own_release_repository() -> GitHubRepository {
    GitHubRepository {
        owner: Owner::try_from(RELEASE_OWNER).expect("the release owner is a GitHub login"),
        repository: RepositoryName::from(env!("CARGO_PKG_NAME")),
    }
}

pub async fn own_release(
    machine: &impl ReadMachine,
) -> Result<Option<ReleaseReading>, ReleaseReadFailure> {
    machine
        .latest_release_anonymously(&own_release_repository())
        .await
}

pub fn own_currency() -> ReleasedBinary {
    ReleasedBinary {
        repository: own_release_repository(),
        asset: AssetPattern::Exact(RELEASE_ASSET.to_owned()),
        entry: ArchiveEntry::try_from(RELEASED_BINARY.to_owned())
            .expect("this crate's own binary names a file"),
        version_arguments: vec!["--version".to_owned()],
        version_word: VersionWord::from(
            NonZeroUsize::new(VERSION_WORD).expect("a word position counts from one"),
        ),
    }
}

pub fn this_build() -> Version {
    Version::try_from(env!("CARGO_PKG_VERSION")).expect("the build stamps a version")
}

/// Whether this run may still replace the running build with its latest release. A build started
/// by the one it replaced has spent that, so one run replaces itself at most once.
///
/// ```
/// # use dotfiles_configurator::{currency::SelfReplacement, version::Version};
/// assert_eq!(SelfReplacement::from(None), SelfReplacement::Available);
/// assert_eq!(
///     SelfReplacement::from(Some(Version::try_from("3.18.0").unwrap())),
///     SelfReplacement::Spent {
///         replaced: Version::try_from("3.18.0").unwrap()
///     }
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfReplacement {
    Available,
    Spent { replaced: Version },
}

impl From<Option<Version>> for SelfReplacement {
    fn from(replaced: Option<Version>) -> Self {
        match replaced {
            None => SelfReplacement::Available,
            Some(replaced) => SelfReplacement::Spent { replaced },
        }
    }
}

#[cfg(test)]
mod tests;
