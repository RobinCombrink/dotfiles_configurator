use std::path::Path;

use estates::{Account, Reached, Read};
use machine_manifest_document::EstateName;

use crate::{
    configuration::GitHubRepository,
    configuration_source::ConfigurationSource,
    confirmation::Asking,
    machine::WriteMachine,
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
    for login in machine
        .held_logins(gh)
        .map_err(SourceReaderUnmet::HeldUnread)?
    {
        let Some(reached) = signed_in_reach(machine, gh, &login)? else {
            continue;
        };
        if machine
            .source_head_commit(gh, repository, &reached)
            .await
            .is_ok()
        {
            return Ok(reached);
        }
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
            Err(cause) => announce(&format!(
                "{} cannot read {repository}: {cause}. gh keeps {0}; sign in with another account.",
                reached.account()
            )),
        }
    }
}
