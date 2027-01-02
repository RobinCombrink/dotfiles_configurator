use {
    crate::{
        convergence::{Impediment, assess::SourceReadings},
        desired_state::{
            ChangeSetResource, ConflictingClaims, DesiredState, ResolvedResource, ResolvedWorkspace,
        },
    },
    anyhow::Result,
    configuration::{Identity, Resource},
    std::{collections::BTreeMap, path::Path},
};

#[derive(Debug)]
pub struct Resolution {
    pub resources: Vec<ChangeSetResource>,
    pub uncloned: Vec<ResolvedWorkspace>,
}

#[derive(Debug, thiserror::Error)]
#[error(
    "{} could not be read, so which crates it holds is unknown: {impediment}",
    .workspace.source().named_with_its_directory()
)]
pub struct WorkspaceUnread {
    pub workspace: ResolvedWorkspace,
    pub impediment: Impediment,
}

pub fn resolve(
    desired_state: &DesiredState,
    readings: &SourceReadings,
    home_directory: &Path,
) -> Result<Resolution> {
    let mut uncloned = Vec::new();
    let mut resources: Vec<ChangeSetResource> = desired_state
        .resources
        .iter()
        .flat_map(|resource| resolved_from(resource, readings))
        .map(ChangeSetResource::Declared)
        .collect();

    for workspace in &desired_state.workspaces {
        match readings.workspace(&workspace.clone_directory()) {
            Ok(Some(reading)) => resources.extend(
                workspace
                    .members(reading)
                    .into_iter()
                    .map(ChangeSetResource::Member),
            ),
            Ok(None) => uncloned.push(workspace.clone()),
            Err(impediment) => {
                return Err(WorkspaceUnread {
                    workspace: workspace.clone(),
                    impediment,
                }
                .into());
            }
        }
    }

    #[cfg(target_family = "windows")]
    if resources
        .iter()
        .any(ChangeSetResource::installs_into_the_cargo_binaries_directory)
    {
        resources.push(ChangeSetResource::CargoBinariesFirst);
    }

    reject_conflicting_claims(&resources, home_directory)?;
    Ok(Resolution {
        resources,
        uncloned,
    })
}

// ADR 0063
fn resolved_from(resource: &ResolvedResource, readings: &SourceReadings) -> Vec<ResolvedResource> {
    let Resource::DirectoryLinks(links) = resource.declared() else {
        return vec![resource.clone()];
    };
    match readings.folders_linked_by(resource) {
        Ok(folders) => folders
            .iter()
            .map(|folder| resource.linking(links.link_to(folder)))
            .collect(),
        Err(_) => vec![resource.clone()],
    }
}

pub(crate) fn reject_conflicting_claims(
    resources: &[ChangeSetResource],
    home_directory: &Path,
) -> Result<(), ConflictingClaims> {
    let mut claimed: BTreeMap<Identity, &ChangeSetResource> = BTreeMap::new();

    for resource in resources {
        let Some(identity) = resource.identity(home_directory) else {
            continue;
        };

        match claimed.get(&identity) {
            None => {
                claimed.insert(identity, resource);
            }
            Some(existing) if existing.resolves_alike(resource, home_directory) => {}
            Some(existing) => {
                return Err(ConflictingClaims {
                    identity,
                    first: Box::new(existing.claim()),
                    second: Box::new(resource.claim()),
                });
            }
        }
    }

    Ok(())
}
