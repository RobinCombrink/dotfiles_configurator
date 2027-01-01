use {
    crate::{
        convergence::Unfetched,
        desired_state::ResolvedWorkspace,
        machine::{
            WriteMachine,
            clone_fetching::{FetchLimit, FetchOutcome},
        },
        reporting::RunReport,
    },
    clock::Deadline,
    configuration::GitHubRepository,
    estates::ReadAnswer,
    futures::{StreamExt, stream},
    std::collections::BTreeSet,
};

#[derive(Debug, Clone, Default)]
pub struct ClonesFetched {
    fetched: usize,
    unfetched: Vec<Unfetched>,
}

impl ClonesFetched {
    // ADR 0056
    pub async fn from_their_remotes(
        workspaces: &[ResolvedWorkspace],
        machine: &impl WriteMachine,
        report: &RunReport,
        limit: FetchLimit,
        deadline: Deadline,
    ) -> Self {
        let mut claimed = BTreeSet::new();
        let clones: Vec<(&ResolvedWorkspace, (&GitHubRepository, ReadAnswer))> = workspaces
            .iter()
            .filter_map(|workspace| Some((workspace, workspace.fetched_from()?)))
            .filter(|(workspace, _)| claimed.insert(workspace.clone_directory()))
            .collect();
        if clones.is_empty() {
            return Self::default();
        }

        let _doing = report.doing("fetching the workspace clones");
        let mut outcomes: Vec<(usize, &ResolvedWorkspace, Option<FetchOutcome>)> =
            stream::iter(clones.into_iter().enumerate())
                .map(async |(position, (workspace, (repository, answer)))| {
                    let outcome = machine
                        .fetch_tracked_branch(
                            &workspace.clone_directory(),
                            repository,
                            &answer,
                            deadline,
                        )
                        .await;
                    (position, workspace, outcome)
                })
                .buffer_unordered(limit.at_once())
                .collect()
                .await;
        outcomes.sort_by_key(|(position, _, _)| *position);

        let mut phase = Self::default();
        for (_, workspace, outcome) in outcomes {
            match outcome {
                Some(FetchOutcome::Fetched) => phase.fetched += 1,
                Some(FetchOutcome::Unfetched(failure)) => phase.unfetched.push(Unfetched {
                    workspace: workspace.clone(),
                    failure,
                }),
                None => {}
            }
        }
        phase
    }

    pub fn fetched_any(&self) -> bool {
        self.fetched > 0
    }

    pub fn unfetched(&self) -> &[Unfetched] {
        &self.unfetched
    }
}
