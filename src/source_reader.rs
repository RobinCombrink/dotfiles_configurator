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
    #[error("{repository}'s owner is in no estate installed on this machine")]
    Unestated { repository: GitHubRepository },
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

pub fn source_reader(
    source: &ConfigurationSource,
    machine: &impl WriteMachine,
    asking: Asking,
    announce: &mut impl FnMut(&str),
) -> Result<SourceReader, SourceReaderUnmet> {
    let ConfigurationSource::GitHubRepository { repository, .. } = source else {
        return Ok(SourceReader::Local);
    };
    let Some((estate, account)) = estate_owning(machine, repository)? else {
        return Err(SourceReaderUnmet::Unestated {
            repository: repository.clone(),
        });
    };
    let gh = gh_within(machine.home_directory());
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
