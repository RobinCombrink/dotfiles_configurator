use std::{collections::BTreeMap, path::Path, sync::Arc};

use estates::{Account, Reached, Read};
use machine_manifest_document::EstateName;

use crate::{
    configuration::GitHubRepository,
    configuration_source::ConfigurationSource,
    confirmation::Asking,
    machine::{HeadUnread, ReadMachine, WriteMachine},
    prerequisite::{self, PrerequisiteUnmet, SignInUnmet, gh_within},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceReader {
    Local,
    Estated {
        estate: EstateName,
        reached: Reached<Read>,
    },
    SignedIn(Reached<Read>),
}

#[derive(Debug, thiserror::Error)]
pub enum SourceReaderUnmet {
    #[error(
        "{repository} needs an account that can read it signed in, and this run has no \
         terminal to ask at: run it from one"
    )]
    NoOneToAsk { repository: GitHubRepository },
    #[error("signing in an account that can read {repository} was abandoned")]
    Abandoned { repository: GitHubRepository },
    #[error(transparent)]
    HeldUnread(estates::HeldUnread),
    #[error(transparent)]
    AnyoneRefused(estates::AnyoneRefused),
    #[error(transparent)]
    EstatesUnread(PrerequisiteUnmet),
    #[error("the sign-in of {account} could not be assessed: {cause}")]
    Unassessed {
        account: Account,
        cause: estates::TokenRefused,
    },
    #[error(transparent)]
    SignIn(SignInUnmet),
    #[error("whether {account} can read {repository} could not be asked: {cause}")]
    HeadUnasked {
        repository: GitHubRepository,
        account: Account,
        cause: String,
    },
    #[error("{account} could not be handed to a client reading {repository}: {cause}")]
    ClientRefused {
        repository: GitHubRepository,
        account: Account,
        cause: String,
    },
}

#[derive(Debug, Default)]
pub struct SourceReaders {
    clients: BTreeMap<GitHubRepository, Arc<octocrab::Octocrab>>,
}

impl SourceReaders {
    pub fn local() -> Self {
        Self::default()
    }

    pub fn of(
        read: &[(ConfigurationSource, SourceReader)],
        machine: &impl ReadMachine,
    ) -> Result<Self, SourceReaderUnmet> {
        let gh = gh_within(machine.home_directory());
        let mut clients = BTreeMap::new();
        for (source, reader) in read {
            let (ConfigurationSource::GitHubRepository { repository, .. }, Some(reached)) =
                (source, reader.reached())
            else {
                continue;
            };
            let client = machine.reading_client(&gh, reached).map_err(|cause| {
                SourceReaderUnmet::ClientRefused {
                    repository: repository.clone(),
                    account: reached.account().clone(),
                    cause,
                }
            })?;
            clients.insert(repository.clone(), client);
        }
        Ok(Self { clients })
    }

    pub fn client(&self, repository: &GitHubRepository) -> Option<&Arc<octocrab::Octocrab>> {
        self.clients.get(repository)
    }
}

impl SourceReader {
    fn reached(&self) -> Option<&Reached<Read>> {
        match self {
            Self::Local => None,
            Self::Estated { reached, .. } | Self::SignedIn(reached) => Some(reached),
        }
    }
}

pub async fn source_reader(
    source: &ConfigurationSource,
    machine: &impl WriteMachine,
    asking: Asking,
    announce: &mut impl FnMut(&str),
) -> Result<SourceReader, SourceReaderUnmet> {
    let ConfigurationSource::GitHubRepository { repository, .. } = source else {
        return Ok(SourceReader::Local);
    };
    let gh = gh_within(machine.home_directory());
    let Some((estate, account)) = estate_owning(machine, repository)? else {
        return signed_in_reader(machine, &gh, repository, asking, announce)
            .await
            .map(SourceReader::SignedIn);
    };
    let reached = match signed_in_reach(machine, &gh, &account)? {
        Some(reached) => reached,
        None => prerequisite::signed_in(machine, &gh, asking, &account, announce)
            .map_err(SourceReaderUnmet::SignIn)?,
    };
    Ok(SourceReader::Estated { estate, reached })
}

fn estate_owning(
    machine: &impl WriteMachine,
    repository: &GitHubRepository,
) -> Result<Option<(EstateName, Account)>, SourceReaderUnmet> {
    let owner = repository.owner.as_ref();
    Ok(prerequisite::installed_estate_files(machine)
        .map_err(SourceReaderUnmet::EstatesUnread)?
        .into_iter()
        .find(|(_, declared)| {
            declared
                .owners()
                .iter()
                .any(|declared_owner| declared_owner.to_string().eq_ignore_ascii_case(owner))
        })
        .map(|(estate, declared)| (estate, declared.account().clone())))
}

fn signed_in_reach(
    machine: &impl WriteMachine,
    gh: &Path,
    account: &Account,
) -> Result<Option<Reached<Read>>, SourceReaderUnmet> {
    machine
        .signed_in_reach(gh, account)
        .map_err(|cause| SourceReaderUnmet::Unassessed {
            account: account.clone(),
            cause,
        })
}

async fn signed_in_reader(
    machine: &impl WriteMachine,
    gh: &Path,
    repository: &GitHubRepository,
    asking: Asking,
    announce: &mut impl FnMut(&str),
) -> Result<Reached<Read>, SourceReaderUnmet> {
    let mut unasked = None;
    for login in machine
        .held_logins(gh)
        .map_err(SourceReaderUnmet::HeldUnread)?
    {
        let reached = match signed_in_reach(machine, gh, &login) {
            Ok(Some(reached)) => reached,
            Ok(None) => continue,
            Err(unassessed) => {
                unasked.get_or_insert(unassessed);
                continue;
            }
        };
        match machine.source_head_commit(gh, repository, &reached).await {
            Ok(_) => return Ok(reached),
            Err(HeadUnread::Unreadable(_)) => {}
            Err(HeadUnread::Unasked(cause)) => {
                unasked.get_or_insert(SourceReaderUnmet::HeadUnasked {
                    repository: repository.clone(),
                    account: login.clone(),
                    cause,
                });
            }
        }
    }
    if let Some(unasked) = unasked {
        return Err(unasked);
    }
    if asking == Asking::Impossible {
        return Err(SourceReaderUnmet::NoOneToAsk {
            repository: repository.clone(),
        });
    }
    loop {
        announce(&format!(
            "Sign in to GitHub with an account that can read {repository}"
        ));
        let reached = match machine.sign_in_anyone(gh, prerequisite::SIGN_IN_DEADLINE) {
            Ok(reached) => reached,
            Err(estates::AnyoneRefused::OutOfTime { .. } | estates::AnyoneRefused::NotSignedIn) => {
                return Err(SourceReaderUnmet::Abandoned {
                    repository: repository.clone(),
                });
            }
            Err(refused) => return Err(SourceReaderUnmet::AnyoneRefused(refused)),
        };
        match machine.source_head_commit(gh, repository, &reached).await {
            Ok(_) => return Ok(reached),
            Err(HeadUnread::Unasked(cause)) => {
                return Err(SourceReaderUnmet::HeadUnasked {
                    repository: repository.clone(),
                    account: reached.account().clone(),
                    cause,
                });
            }
            Err(HeadUnread::Unreadable(cause)) => announce(&format!(
                "{} cannot read {repository}: {cause}. gh keeps {0}; sign in with another account.",
                reached.account()
            )),
        }
    }
}

#[derive(Debug)]
pub enum PlannedReaders {
    Ready(SourceReaders),
    SignInFirst(Vec<String>),
}

pub async fn readers_applying(
    sources: &[ConfigurationSource],
    machine: &impl WriteMachine,
    asking: Asking,
    announce: &mut impl FnMut(&str),
) -> Result<SourceReaders, SourceReaderUnmet> {
    let mut read = Vec::new();
    for source in sources {
        let reader = source_reader(source, machine, asking, announce).await?;
        read.push((source.clone(), reader));
    }
    SourceReaders::of(&read, machine)
}

pub async fn readers_planning(
    sources: &[ConfigurationSource],
    machine: &impl WriteMachine,
) -> Result<PlannedReaders, SourceReaderUnmet> {
    let mut read = Vec::new();
    let mut sign_ins = Vec::new();
    for source in sources {
        match source_reader(source, machine, Asking::Impossible, &mut |_| {}).await {
            Ok(reader) => read.push((source.clone(), reader)),
            Err(unmet) => match unmet.sign_in_apply_would_make() {
                Some(sign_in) => sign_ins.push(sign_in),
                None => return Err(unmet),
            },
        }
    }
    if !sign_ins.is_empty() {
        return Ok(PlannedReaders::SignInFirst(sign_ins));
    }
    SourceReaders::of(&read, machine).map(PlannedReaders::Ready)
}

impl SourceReaderUnmet {
    fn sign_in_apply_would_make(&self) -> Option<String> {
        match self {
            Self::NoOneToAsk { repository } => {
                Some(format!("sign in an account that can read {repository}"))
            }
            Self::SignIn(SignInUnmet::Failed(prerequisite::SignInFailure::NoOneToAsk {
                account,
            })) => Some(format!("sign in {account}")),
            Self::Abandoned { .. }
            | Self::HeldUnread(_)
            | Self::AnyoneRefused(_)
            | Self::EstatesUnread(_)
            | Self::Unassessed { .. }
            | Self::HeadUnasked { .. }
            | Self::SignIn(_)
            | Self::ClientRefused { .. } => None,
        }
    }
}
