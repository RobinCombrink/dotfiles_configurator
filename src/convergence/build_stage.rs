use {
    crate::{
        configuration::CrateName,
        convergence::{Change, SourceReadings},
        desired_state::ChangeSetResource,
        machine::{
            WorkspaceBuild, WriteMachine,
            build_cache::{CloneName, KeptBuilds},
            build_reading::{BuiltMember, WorkspaceBuilt},
        },
        reporting::{Entry, EntryOutcome, RunReport},
    },
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
    },
};

pub type BuiltMembers = BTreeMap<(PathBuf, CrateName), BuiltMember>;

pub fn workspace_builds<'readings, 'change>(
    changes: impl IntoIterator<Item = &'change Change>,
    readings: &'readings SourceReadings,
) -> Vec<WorkspaceBuild<'readings>> {
    let mut changed: BTreeMap<PathBuf, BTreeSet<CrateName>> = BTreeMap::new();
    for change in changes {
        let ChangeSetResource::Member(member) = &change.resource else {
            continue;
        };

        changed
            .entry(member.clone_directory())
            .or_default()
            .insert(member.crate_name().clone());
    }

    changed
        .into_iter()
        .filter_map(|(clone_directory, members)| {
            let reading = readings.resolved_workspace(&clone_directory).ok()?;
            WorkspaceBuild::of(clone_directory, reading, members)
        })
        .collect()
}

// ADR 0060
pub async fn build(
    builds: &[WorkspaceBuild<'_>],
    declared: BTreeSet<CloneName>,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> BuiltMembers {
    let mut built = BTreeMap::new();
    if builds.is_empty() {
        return built;
    }

    machine.reap_builds_except(&KeptBuilds {
        revisions: builds
            .iter()
            .map(|build| build.source().revision().clone())
            .collect(),
        declared,
    });
    for build in builds {
        let entry = Entry::workspace_build(build);
        let WorkspaceBuilt {
            members,
            unfinished,
        } = report
            .converging(&entry, machine.build_workspace_members(build))
            .await;
        built.extend(members.into_iter().map(|member| {
            let clone_directory = build.source().clone_directory().to_path_buf();
            ((clone_directory, member.crate_name.clone()), member)
        }));
        let Some(error) = unfinished else {
            report.entry_finished(&entry, EntryOutcome::Converged);
            continue;
        };

        let reason = format!(
            "the build of {build} did not finish, so each member it did not build builds in its \
             own install: {error:#}"
        );
        report.note(&reason);
        report.entry_finished(&entry, EntryOutcome::Failed { reason });
    }
    built
}
