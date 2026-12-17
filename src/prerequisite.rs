use std::{
    fmt::{self, Display},
    path::{Path, PathBuf},
    time::Duration,
};

use estates::{Account, EstateFile, Reached, Read, SignInRefused};
use machine_manifest_document::{EstateName, MANIFEST_DIRECTORY};

use crate::{
    configuration::{AssetPattern, GitHubRepository, RepositoryName, RepositoryOwner},
    confirmation::Asking,
    machine::{ReadMachine, WriteMachine, release_reading::ReleaseReadFailure},
};

const GH_OWNER: &str = "cli";
const GH_REPOSITORY: &str = "cli";
const BINARIES_DIRECTORY: &str = "bin";
const ESTATES_DIRECTORY: &str = "estates";
const ESTATE_FILE: &str = "estate.json";

pub const SIGN_IN_DEADLINE: Duration = Duration::from_secs(10 * 60);

pub fn gh_repository() -> GitHubRepository {
    GitHubRepository {
        owner: RepositoryOwner::from(GH_OWNER),
        repository: RepositoryName::from(GH_REPOSITORY),
    }
}

/// ```
/// use std::path::Path;
///
/// use dotfiles_configurator::prerequisite::gh_within;
///
/// let gh = gh_within(Path::new("/home/alice"));
///
/// assert!(gh.starts_with(Path::new("/home/alice").join(".dotconfig").join("bin")));
/// ```
pub fn gh_within(home: &Path) -> PathBuf {
    prerequisites_within(home).join(gh_file_name(std::env::consts::OS))
}

/// ```
/// use std::path::Path;
///
/// use dotfiles_configurator::prerequisite::{gh_within, prerequisites_within};
///
/// let home = Path::new("/home/alice");
///
/// assert_eq!(gh_within(home).parent(), Some(prerequisites_within(home).as_path()));
/// ```
pub fn prerequisites_within(home: &Path) -> PathBuf {
    home.join(MANIFEST_DIRECTORY).join(BINARIES_DIRECTORY)
}

fn gh_file_name(os: &str) -> &'static str {
    match os {
        "windows" => "gh.exe",
        _ => "gh",
    }
}

/// ```
/// use dotfiles_configurator::prerequisite::gh_asset_for;
///
/// let linux = gh_asset_for("linux", "x86_64").expect("gh ships for Linux");
///
/// assert!(linux.matches("gh_2.89.0_linux_amd64.tar.gz"));
/// assert!(!linux.matches("gh_2.89.0_linux_amd64.deb"));
/// assert!(gh_asset_for("windows", "x86_64").unwrap().matches("gh_2.89.0_windows_amd64.zip"));
/// assert!(gh_asset_for("macos", "aarch64").unwrap().matches("gh_2.89.0_macOS_arm64.zip"));
/// assert!(gh_asset_for("freebsd", "x86_64").is_none());
/// ```
pub fn gh_asset_for(os: &str, arch: &str) -> Option<AssetPattern> {
    let (platform, archive) = match os {
        "linux" => ("linux", "tar.gz"),
        "windows" => ("windows", "zip"),
        "macos" => ("macOS", "zip"),
        _ => return None,
    };
    let architecture = match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(AssetPattern::EndsWith(format!(
        "_{platform}_{architecture}.{archive}"
    )))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInStanding {
    Held,
    Expired,
    Absent,
}

impl Display for SignInStanding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Held => "signed in",
            Self::Expired => "signed in, expired",
            Self::Absent => "not signed in",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub estate: EstateName,
    pub account: Account,
    pub standing: SignInStanding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prerequisites {
    GhAbsent { gh: PathBuf },
    Ready { gh: PathBuf, sign_ins: Vec<SignIn> },
}

#[derive(Debug, thiserror::Error)]
pub enum PrerequisiteUnmet {
    #[error("gh's latest release could not be read: {0}")]
    ReleaseUnread(ReleaseReadFailure),
    #[error("gh has published no release")]
    NothingPublished,
    #[error("gh publishes no release for {os} on {arch}")]
    NoPlatformRelease { os: String, arch: String },
    #[error("gh's latest release holds no {0}")]
    NoAsset(AssetPattern),
    #[error("gh could not be installed at {}: {cause:#}", .gh.display())]
    NotInstalled { gh: PathBuf, cause: anyhow::Error },
    #[error("the {estate} estate's estate.json could not be read: {cause}")]
    EstateUnread { estate: String, cause: String },
    #[error("the sign-in of {account} could not be assessed: {cause}")]
    Unassessed {
        account: Account,
        cause: estates::TokenRefused,
    },
}

impl Display for Prerequisites {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GhAbsent { gh } => write!(
                formatter,
                "  install gh from cli/cli's latest release at {}",
                gh.display()
            ),
            Self::Ready { sign_ins, .. } => {
                for sign_in in sign_ins {
                    let verb = match sign_in.standing {
                        SignInStanding::Held => "  signed in",
                        SignInStanding::Expired | SignInStanding::Absent => "  sign in",
                    };
                    writeln!(
                        formatter,
                        "{verb} {} for the {} estate ({})",
                        sign_in.account, sign_in.estate, sign_in.standing
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl Prerequisites {
    pub fn are_met(&self) -> bool {
        match self {
            Self::GhAbsent { .. } => false,
            Self::Ready { sign_ins, .. } => sign_ins
                .iter()
                .all(|sign_in| sign_in.standing == SignInStanding::Held),
        }
    }
}

pub fn assessed(machine: &impl ReadMachine) -> Result<Prerequisites, PrerequisiteUnmet> {
    let gh = gh_within(machine.home_directory());
    if !machine.path_exists(&gh) {
        return Ok(Prerequisites::GhAbsent { gh });
    }
    let sign_ins = installed_estates(machine)?
        .into_iter()
        .map(|(estate, account)| {
            machine
                .sign_in_standing(&gh, &account)
                .map(|standing| SignIn {
                    estate,
                    account: account.clone(),
                    standing,
                })
                .map_err(|cause| PrerequisiteUnmet::Unassessed { account, cause })
        })
        .collect::<Result<_, _>>()?;
    Ok(Prerequisites::Ready { gh, sign_ins })
}

pub async fn installed(machine: &impl WriteMachine) -> Result<Prerequisites, PrerequisiteUnmet> {
    let gh = gh_within(machine.home_directory());
    if !machine.path_exists(&gh) {
        install_gh(machine, &gh).await?;
    }
    assessed(machine)
}

async fn install_gh(machine: &impl WriteMachine, gh: &Path) -> Result<(), PrerequisiteUnmet> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let pattern = gh_asset_for(os, arch).ok_or_else(|| PrerequisiteUnmet::NoPlatformRelease {
        os: os.to_owned(),
        arch: arch.to_owned(),
    })?;
    let release = machine
        .latest_release_anonymously(&gh_repository())
        .await
        .map_err(PrerequisiteUnmet::ReleaseUnread)?
        .ok_or(PrerequisiteUnmet::NothingPublished)?;
    let asset = release
        .assets
        .iter()
        .find(|asset| pattern.matches(&asset.name))
        .ok_or(PrerequisiteUnmet::NoAsset(pattern.clone()))?;
    machine
        .install_gh(asset, gh)
        .await
        .map_err(|cause| PrerequisiteUnmet::NotInstalled {
            gh: gh.to_path_buf(),
            cause,
        })
}

fn installed_estates(
    machine: &impl ReadMachine,
) -> Result<Vec<(EstateName, Account)>, PrerequisiteUnmet> {
    Ok(installed_estate_files(machine)?
        .into_iter()
        .map(|(name, declared)| (name, declared.account().clone()))
        .collect())
}

pub(crate) fn installed_estate_files(
    machine: &impl ReadMachine,
) -> Result<Vec<(EstateName, EstateFile)>, PrerequisiteUnmet> {
    let estates_directory = machine
        .home_directory()
        .join(MANIFEST_DIRECTORY)
        .join(ESTATES_DIRECTORY);
    if !machine.path_exists(&estates_directory) {
        return Ok(Vec::new());
    }
    let unread = |estate: &Path, cause: String| PrerequisiteUnmet::EstateUnread {
        estate: estate.display().to_string(),
        cause,
    };
    let mut installed = Vec::new();
    for folder in machine
        .directory_entries(&estates_directory)
        .map_err(|failure| unread(&estates_directory, failure.to_string()))?
    {
        let Some(name) = folder
            .file_name()
            .and_then(|name| EstateName::try_from(name.to_string_lossy().as_ref()).ok())
        else {
            continue;
        };
        let file = folder.join(ESTATE_FILE);
        let Some(text) = machine
            .text_file_at(&file)
            .map_err(|failure| unread(&folder, failure.to_string()))?
        else {
            continue;
        };
        let declared = EstateFile::decoded(&text).map_err(|misfit| {
            unread(
                &folder,
                format!("at field `{}`: {}", misfit.field, misfit.cause),
            )
        })?;
        installed.push((name, declared));
    }
    installed.sort_by(|(one, _), (other, _)| one.cmp(other));
    Ok(installed)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignInFailure {
    #[error("signing in {account} was abandoned before gh finished it")]
    Abandoned { account: Account },
    #[error("{account} needs signing in, and this run has no terminal to ask at: run it from one")]
    NoOneToAsk { account: Account },
}

#[derive(Debug, thiserror::Error)]
pub enum SignInUnmet {
    #[error(transparent)]
    Failed(SignInFailure),
    #[error(transparent)]
    Refused(SignInRefused),
}

pub fn signed_in(
    machine: &impl WriteMachine,
    gh: &Path,
    asking: Asking,
    account: &Account,
    announce: &mut impl FnMut(&str),
) -> Result<Reached<Read>, SignInUnmet> {
    if asking == Asking::Impossible {
        return Err(SignInUnmet::Failed(SignInFailure::NoOneToAsk {
            account: account.clone(),
        }));
    }
    loop {
        announce(&format!(
            "Sign in to GitHub as {account}: gh opens the browser, and gives up after {} minutes",
            SIGN_IN_DEADLINE.as_secs() / 60
        ));
        match machine.sign_in(gh, account, SIGN_IN_DEADLINE) {
            Ok(reached) => return Ok(reached),
            Err(SignInRefused::OutOfTime { .. } | SignInRefused::NotSignedIn { .. }) => {
                return Err(SignInUnmet::Failed(SignInFailure::Abandoned {
                    account: account.clone(),
                }));
            }
            Err(SignInRefused::SignedInAsAnother { login, .. }) => announce(&format!(
                "That signed in {login}, not {account}. gh keeps {login}; sign in as {account}."
            )),
            Err(refused) => return Err(SignInUnmet::Refused(refused)),
        }
    }
}

#[derive(Debug)]
pub struct UnsignedIn {
    pub sign_in: SignIn,
    pub unmet: SignInUnmet,
}

impl Display for UnsignedIn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} for the {} estate is not signed in: {}",
            self.sign_in.account, self.sign_in.estate, self.unmet
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInsDue {
    gh: PathBuf,
    sign_ins: Vec<SignIn>,
    asking: Asking,
}

impl SignInsDue {
    pub fn of(prerequisites: &Prerequisites, asking: Asking) -> Self {
        let (gh, sign_ins) = match prerequisites {
            Prerequisites::GhAbsent { gh } => (gh.clone(), Vec::new()),
            Prerequisites::Ready { gh, sign_ins } => (
                gh.clone(),
                sign_ins
                    .iter()
                    .filter(|sign_in| sign_in.standing != SignInStanding::Held)
                    .cloned()
                    .collect(),
            ),
        };
        Self {
            gh,
            sign_ins,
            asking,
        }
    }

    pub fn none() -> Self {
        Self {
            gh: PathBuf::new(),
            sign_ins: Vec::new(),
            asking: Asking::Impossible,
        }
    }

    pub fn are_due(&self) -> bool {
        !self.sign_ins.is_empty()
    }

    pub fn converged(
        &self,
        machine: &impl WriteMachine,
        announce: &mut impl FnMut(&str),
    ) -> Vec<UnsignedIn> {
        let mut unsigned = Vec::new();
        for sign_in in &self.sign_ins {
            if let Err(unmet) =
                signed_in(machine, &self.gh, self.asking, &sign_in.account, announce)
            {
                unsigned.push(UnsignedIn {
                    sign_in: sign_in.clone(),
                    unmet,
                });
            }
        }
        unsigned
    }
}
