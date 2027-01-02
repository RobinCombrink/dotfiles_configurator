use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Display},
    path::{Path, PathBuf},
    time::Duration,
};

use estates::{
    Account, Announcement, AnotherAccount, AsAccount, Assessment, EstateFile, Reached, Read,
    SignInRefused, Sought, Unsigned,
};
use github_owner::Owner;
use machine_manifest_document::{EstateName, MANIFEST_DIRECTORY};

use {
    crate::{
        confirmation::Asking,
        convergence::{ChangeSet, UnreadableReason},
        ending::Convergence,
        machine::{
            ReadMachine, WriteMachine,
            release_reading::{NoMatchingAsset, ReleaseReadFailure},
        },
    },
    configuration::{AssetPattern, BinaryName, GitHubRepository, RepositoryName},
};

const GH: &str = "gh";
const GH_OWNER: &str = "cli";
const GH_REPOSITORY: &str = "cli";
const BINARIES_DIRECTORY: &str = "bin";

pub const SIGN_IN_DEADLINE: Duration = Duration::from_secs(10 * 60);

pub fn gh_repository() -> GitHubRepository {
    GitHubRepository {
        owner: Owner::try_from(GH_OWNER).expect("the GitHub CLI's owner is a GitHub login"),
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
    let gh = BinaryName::try_from(GH).expect("gh is a binary name");
    prerequisites_within(home).join(gh.file_name())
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
pub fn gh_asset_for(operating_system: &str, architecture: &str) -> Option<AssetPattern> {
    let (platform, archive) = match operating_system {
        "linux" => ("linux", "tar.gz"),
        "windows" => ("windows", "zip"),
        "macos" => ("macOS", "zip"),
        _ => return None,
    };
    let architecture_as_gh_spells_it = match architecture {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(AssetPattern::EndsWith(format!(
        "_{platform}_{architecture_as_gh_spells_it}.{archive}"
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

impl SignInStanding {
    pub fn needs_a_sign_in(self) -> bool {
        match self {
            Self::Held => false,
            Self::Expired | Self::Absent => true,
        }
    }
}

impl From<&Assessment> for SignInStanding {
    fn from(assessment: &Assessment) -> Self {
        match assessment {
            Assessment::Held(_) => Self::Held,
            Assessment::Expired => Self::Expired,
            Assessment::Absent => Self::Absent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub estate: EstateName,
    pub account: Account,
    pub standing: SignInStanding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnassessedSignIn {
    pub estate: EstateName,
    pub account: Account,
    pub cause: String,
}

impl Display for UnassessedSignIn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} for the {} estate could not be assessed: {}",
            self.account, self.estate, self.cause
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the {estate} estate's estate.json could not be read: {cause}")]
pub struct EstateUnread {
    pub estate: String,
    pub cause: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStandings {
    Checked {
        sign_ins: Vec<SignIn>,
        unassessed: Vec<UnassessedSignIn>,
    },
    Unchecked(EstateUnread),
}

impl Display for SignInStandings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Checked {
                sign_ins,
                unassessed,
            } => {
                for sign_in in sign_ins {
                    let verb = match sign_in.standing.needs_a_sign_in() {
                        true => "  sign in",
                        false => "  signed in",
                    };
                    writeln!(
                        formatter,
                        "{verb} {} for the {} estate ({})",
                        sign_in.account, sign_in.estate, sign_in.standing
                    )?;
                }
                for sign_in in unassessed {
                    writeln!(formatter, "  {sign_in}")?;
                }
                Ok(())
            }
            Self::Unchecked(unread) => {
                writeln!(formatter, "  no sign-in could be checked: {unread}")
            }
        }
    }
}

impl SignInStandings {
    pub fn convergence_of_a_plan(&self, change_set: &ChangeSet) -> Convergence {
        match change_set.is_converged() && self.are_all_held() {
            true => Convergence::Converged,
            false => Convergence::Unconverged,
        }
    }

    pub fn are_all_held(&self) -> bool {
        match self {
            Self::Unchecked(_) => false,
            Self::Checked {
                sign_ins,
                unassessed,
            } => {
                unassessed.is_empty()
                    && sign_ins
                        .iter()
                        .all(|sign_in| !sign_in.standing.needs_a_sign_in())
            }
        }
    }

    pub fn sign_in_of(&self, account: &Account) -> Result<Option<&SignIn>, UnreadableReason> {
        let (sign_ins, unassessed) = match self {
            Self::Checked {
                sign_ins,
                unassessed,
            } => (sign_ins, unassessed),
            Self::Unchecked(unread) => {
                return Err(UnreadableReason::SignInsUnassessed {
                    cause: format!("every estate's account could not be assessed: {unread}"),
                });
            }
        };
        match unassessed
            .iter()
            .find(|sign_in| sign_in.account == *account)
        {
            Some(sign_in) => Err(UnreadableReason::SignInsUnassessed {
                cause: format!(
                    "{} could not be assessed: {}",
                    sign_in.account, sign_in.cause
                ),
            }),
            None => Ok(sign_ins.iter().find(|sign_in| sign_in.account == *account)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct AsAReaderOf(GitHubRepository);

impl From<GitHubRepository> for AsAReaderOf {
    fn from(repository: GitHubRepository) -> Self {
        Self(repository)
    }
}

impl Display for AsAReaderOf {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "with an account that can read {}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CannotRead {
    pub account: Account,
    pub repository: GitHubRepository,
    pub cause: String,
}

impl Display for CannotRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} cannot read {}: {}",
            self.account, self.repository, self.cause
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInAnnouncement {
    ForAnAccount(Announcement<AsAccount, AnotherAccount>),
    ForAReader(Announcement<AsAReaderOf, CannotRead>),
}

impl Display for SignInAnnouncement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ForAnAccount(announcement) => Display::fmt(announcement, formatter),
            Self::ForAReader(announcement) => Display::fmt(announcement, formatter),
        }
    }
}

impl From<Announcement<AsAccount, AnotherAccount>> for SignInAnnouncement {
    fn from(announcement: Announcement<AsAccount, AnotherAccount>) -> Self {
        Self::ForAnAccount(announcement)
    }
}

impl From<Announcement<AsAReaderOf, CannotRead>> for SignInAnnouncement {
    fn from(announcement: Announcement<AsAReaderOf, CannotRead>) -> Self {
        Self::ForAReader(announcement)
    }
}

// ADR 0055
#[derive(Debug)]
pub struct SignInCheck {
    estates: Result<Vec<(EstateName, EstateFile)>, EstateUnread>,
    assessed: BTreeMap<Account, Result<Assessment, String>>,
}

impl SignInCheck {
    pub fn made_on(machine: &impl ReadMachine) -> Self {
        let estates = installed_estate_files(machine);
        let mut assessed = BTreeMap::new();
        for (_, declared) in estates.iter().flatten() {
            assessed
                .entry(declared.account().clone())
                .or_insert_with(|| assessment_of(declared.account(), machine));
        }
        Self { estates, assessed }
    }

    pub fn standings(&self) -> SignInStandings {
        let estates = match &self.estates {
            Ok(estates) => estates,
            Err(unread) => return SignInStandings::Unchecked(unread.clone()),
        };
        let mut sign_ins = Vec::new();
        let mut unassessed = Vec::new();
        for (estate, declared) in estates {
            let (estate, account) = (estate.clone(), declared.account().clone());
            match &self.assessed[&account] {
                Ok(assessment) => sign_ins.push(SignIn {
                    estate,
                    account,
                    standing: assessment.into(),
                }),
                Err(cause) => unassessed.push(UnassessedSignIn {
                    estate,
                    account,
                    cause: cause.clone(),
                }),
            }
        }
        SignInStandings::Checked {
            sign_ins,
            unassessed,
        }
    }

    pub(crate) fn account_reaching(&self, owner: &Owner) -> Result<Option<Account>, EstateUnread> {
        let estates = self.estates.as_ref().map_err(Clone::clone)?;
        Ok(estates
            .iter()
            .find(|(_, declared)| declared.owners().contains(owner))
            .map(|(_, declared)| declared.account().clone()))
    }

    pub(crate) fn reached(
        &mut self,
        account: &Account,
        machine: &impl ReadMachine,
    ) -> Result<Option<Reached<Read>>, String> {
        match self
            .assessed
            .entry(account.clone())
            .or_insert_with(|| assessment_of(account, machine))
        {
            Ok(Assessment::Held(reached)) => Ok(Some(reached.clone())),
            Ok(Assessment::Expired | Assessment::Absent) => Ok(None),
            Err(cause) => Err(cause.clone()),
        }
    }

    pub(crate) async fn signing_in<Kind: Sought>(
        &mut self,
        sought: &Kind,
        machine: &impl WriteMachine,
        announce: &mut impl FnMut(SignInAnnouncement),
    ) -> Result<Kind::Satisfaction, Unsigned<Kind::Obstacle>>
    where
        SignInAnnouncement: From<Announcement<Kind::Wanted, Kind::Misfit>>,
    {
        estates::sign_in(
            sought,
            SIGN_IN_DEADLINE,
            |within| {
                let reached = machine.sign_in(within)?;
                self.assessed.insert(
                    reached.account().clone(),
                    Ok(Assessment::Held(reached.clone())),
                );
                Ok(reached)
            },
            &mut |announcement| announce(announcement.into()),
        )
        .await
    }

    fn next_due(&self, attempted: &BTreeSet<Account>) -> Option<SignIn> {
        match self.standings() {
            SignInStandings::Checked { sign_ins, .. } => sign_ins.into_iter().find(|sign_in| {
                sign_in.standing.needs_a_sign_in() && !attempted.contains(&sign_in.account)
            }),
            SignInStandings::Unchecked(_) => None,
        }
    }
}

fn assessment_of(account: &Account, machine: &impl ReadMachine) -> Result<Assessment, String> {
    machine
        .assess_sign_in(account)
        .map_err(|refused| refused.to_string())
}

#[derive(Debug, thiserror::Error)]
pub enum PrerequisiteUnmet {
    #[error("gh's latest release could not be read: {0}")]
    ReleaseUnread(ReleaseReadFailure),
    #[error("gh has published no release")]
    NothingPublished,
    #[error("gh publishes no release for {operating_system} on {architecture}")]
    NoPlatformRelease {
        operating_system: String,
        architecture: String,
    },
    #[error("gh's latest release cannot be installed here: {0}")]
    NoAsset(NoMatchingAsset),
    #[error("gh could not be installed at {}: {cause:#}", .gh.display())]
    NotInstalled { gh: PathBuf, cause: anyhow::Error },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("install gh from cli/cli's latest release at {}", .gh.display())]
pub struct GhAbsent {
    pub gh: PathBuf,
}

pub fn present(machine: &impl ReadMachine) -> Result<(), GhAbsent> {
    let gh = gh_within(machine.home_directory());
    match machine.path_exists(&gh) {
        true => Ok(()),
        false => Err(GhAbsent { gh }),
    }
}

pub async fn installed(machine: &impl WriteMachine) -> Result<(), PrerequisiteUnmet> {
    match present(machine) {
        Ok(()) => Ok(()),
        Err(GhAbsent { gh }) => install_gh(machine, &gh).await,
    }
}

async fn install_gh(machine: &impl WriteMachine, gh: &Path) -> Result<(), PrerequisiteUnmet> {
    let (operating_system, architecture) = (std::env::consts::OS, std::env::consts::ARCH);
    let pattern = gh_asset_for(operating_system, architecture).ok_or_else(|| {
        PrerequisiteUnmet::NoPlatformRelease {
            operating_system: operating_system.to_owned(),
            architecture: architecture.to_owned(),
        }
    })?;
    let release = machine
        .latest_release_anonymously(&gh_repository())
        .await
        .map_err(PrerequisiteUnmet::ReleaseUnread)?
        .ok_or(PrerequisiteUnmet::NothingPublished)?;
    let asset = release
        .asset_matching(&pattern)
        .map_err(PrerequisiteUnmet::NoAsset)?;
    machine
        .install_gh(asset, gh)
        .await
        .map_err(|cause| PrerequisiteUnmet::NotInstalled {
            gh: gh.to_path_buf(),
            cause,
        })
}

fn installed_estate_files(
    machine: &impl ReadMachine,
) -> Result<Vec<(EstateName, EstateFile)>, EstateUnread> {
    let home = machine.home_directory();
    let estates_directory = estates::estates_directory_within(home);
    if !machine.path_exists(&estates_directory) {
        return Ok(Vec::new());
    }
    let unread = |estate: &Path, cause: String| EstateUnread {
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
        let file = estates::estate_file_within(home, &name);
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

#[derive(Debug, thiserror::Error)]
pub enum SignInUnmet {
    #[error("this run has no terminal to ask at: run it from one")]
    NoOneToAsk,
    #[error(transparent)]
    Refused(SignInRefused),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SigningIn {
    asking: Asking,
}

#[derive(Debug, Default)]
pub struct PassSignIns {
    pub signed_in: Vec<Account>,
    pub unsigned: Vec<UnsignedIn>,
}

impl SigningIn {
    pub fn asking(asking: Asking) -> Self {
        Self { asking }
    }

    pub fn none() -> Self {
        Self::asking(Asking::Impossible)
    }

    pub async fn converged_in_pass(
        &self,
        machine: &impl WriteMachine,
        check: &mut SignInCheck,
        attempted: &mut BTreeSet<Account>,
        announce: &mut impl FnMut(SignInAnnouncement),
    ) -> PassSignIns {
        let mut pass = PassSignIns::default();
        while let Some(sign_in) = check.next_due(attempted) {
            attempted.insert(sign_in.account.clone());
            let unmet = match self.asking {
                Asking::Impossible => SignInUnmet::NoOneToAsk,
                Asking::Possible => {
                    match check.signing_in(&sign_in.account, machine, announce).await {
                        Ok(_) => {
                            pass.signed_in.push(sign_in.account);
                            continue;
                        }
                        Err(Unsigned::Refused(refused)) => SignInUnmet::Refused(refused),
                    }
                }
            };
            pass.unsigned.push(UnsignedIn { sign_in, unmet });
        }
        pass
    }
}
