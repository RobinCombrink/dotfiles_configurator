use {
    crate::{configuration_source::EnvironmentFailure, machine::HeadUnread},
    anyhow::Result,
    configuration::{GitCommit, GitHubRepository},
    octocrab::{Octocrab, models::repos::Content},
    serde::Deserialize,
    std::sync::Arc,
};

#[derive(Deserialize)]
struct HeadCommit {
    sha: NamedCommit,
}

#[derive(Deserialize)]
#[serde(try_from = "String")]
struct NamedCommit(GitCommit);

impl TryFrom<String> for NamedCommit {
    type Error = String;

    fn try_from(sha: String) -> Result<Self, Self::Error> {
        GitCommit::try_from(sha).map(Self).map_err(|refusal| {
            format!("{refusal}; a commit is named by its full 40-character hash")
        })
    }
}

pub async fn head_commit(
    repository: &GitHubRepository,
    octocrab: &Arc<Octocrab>,
) -> Result<GitCommit, HeadUnread> {
    let route = format!(
        "/repos/{}/{}/commits/HEAD",
        repository.owner, repository.repository
    );
    let head: HeadCommit = octocrab
        .get(route, None::<&()>)
        .await
        .map_err(|failure| head_unread_of(&failure))?;

    Ok(head.sha.0)
}

fn head_unread_of(failure: &octocrab::Error) -> HeadUnread {
    let detail = told_with_causes(failure);
    match failure {
        octocrab::Error::GitHub { source, .. }
            if refuses_the_account(source.status_code.as_u16(), &source.message) =>
        {
            HeadUnread::Unreadable(detail)
        }
        _ => HeadUnread::Unasked(detail),
    }
}

pub(crate) fn told_with_causes(failure: &(dyn std::error::Error + 'static)) -> String {
    anyhow::Chain::new(failure)
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

fn refuses_the_account(status: u16, message: &str) -> bool {
    match status {
        404 => true,
        403 => !message.to_ascii_lowercase().contains("rate limit"),
        _ => false,
    }
}

pub async fn get_file_contents(
    repository: &GitHubRepository,
    file_path: &str,
    at: &GitCommit,
    octocrab: &Arc<Octocrab>,
) -> Result<Vec<Result<String>>, EnvironmentFailure> {
    let contents = octocrab
        .repos(
            repository.owner.as_declared(),
            repository.repository.as_ref(),
        )
        .get_content()
        .path(file_path.to_owned())
        .r#ref(at.as_str())
        .send()
        .await
        .map_err(|failure| EnvironmentFailure::GitHubFetch {
            path: repository.path_named(file_path),
            failure,
        })?;

    Ok(contents
        .items
        .iter()
        .map(|item| Ok(decoded_content_of(item, repository)?))
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "Could not read {}: GitHub reported it as a {kind} and carried no content for it",
    repository.path_named(path)
)]
struct NoContent {
    repository: GitHubRepository,
    path: String,
    kind: String,
}

fn decoded_content_of(item: &Content, repository: &GitHubRepository) -> Result<String, NoContent> {
    item.decoded_content().ok_or_else(|| NoContent {
        repository: repository.clone(),
        path: item.path.clone(),
        kind: item.r#type.clone(),
    })
}

pub async fn list_directory(
    repository: &GitHubRepository,
    directory: &str,
    at: &GitCommit,
    octocrab: &Arc<Octocrab>,
) -> Result<Vec<Content>, EnvironmentFailure> {
    octocrab
        .repos(
            repository.owner.as_declared(),
            repository.repository.as_ref(),
        )
        .get_content()
        .path(directory.to_owned())
        .r#ref(at.as_str())
        .send()
        .await
        .map_err(|failure| EnvironmentFailure::GitHubFetch {
            path: repository.path_named(directory),
            failure,
        })
        .map(|contents| contents.items)
}

#[cfg(test)]
mod tests;
