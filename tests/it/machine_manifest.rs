use crate::{
    declarations::{Reporting, enacted, manifest_for, rendered},
    fake_machine::{FakeMachine, home_directory_path},
    planned_run::holding_a_version_1_manifest,
};
use machine_manifest_document::EitherGeneration;
use {
    configuration::{Host, Labels, MachineClass, MachineManifest},
    dotfiles_configurator::{
        convergence::{DriftReason, plan},
        desired_state::DesiredState,
        planned_run::PlannedRun,
        reporting::RunKind,
        subcommand::Apply,
    },
};

fn recording(manifest: MachineManifest) -> DesiredState {
    DesiredState::of(Vec::new(), rendered(manifest), &home_directory_path())
        .expect("a desired state carrying only what every change set carries")
}

fn read_back_from(machine: &FakeMachine) -> MachineManifest {
    let held = machine
        .machine_manifest()
        .expect("the machine holds a manifest");
    serde_json::from_str::<EitherGeneration>(&held)
        .expect("a manifest of either generation")
        .into()
}

async fn drift_of(desired_state: &DesiredState, machine: &FakeMachine) -> Vec<DriftReason> {
    let (change_set, _) = plan(
        desired_state,
        machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect("a plan");
    change_set
        .changes
        .into_iter()
        .map(|change| change.reason)
        .collect()
}

async fn applied(manifest: MachineManifest, machine: &FakeMachine) {
    enacted(
        &recording(manifest),
        machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;
}

fn work_manifest_on(host: Host) -> MachineManifest {
    MachineManifest {
        labels: Labels {
            class: MachineClass::Work,
            host,
        },
        ..manifest_for(MachineClass::Work)
    }
}

#[tokio::test]
async fn a_version_1_manifest_recording_the_same_facts_is_drift() {
    let machine = FakeMachine::default();
    holding_a_version_1_manifest(&machine, "work");
    let same_facts = read_back_from(&machine);

    let drift = drift_of(&recording(same_facts), &machine).await;

    assert!(
        matches!(drift.as_slice(), [DriftReason::ManifestDiffers]),
        "{drift:?}"
    );
}

#[tokio::test]
async fn an_apply_rewrites_a_version_1_manifest_whole_for_either_host() {
    for host in [Host::Workstation, Host::Cloud] {
        let machine = FakeMachine::default();
        holding_a_version_1_manifest(&machine, "work");
        let manifest = work_manifest_on(host);

        applied(manifest.clone(), &machine).await;

        assert_eq!(
            machine.machine_manifest().as_deref(),
            Some(rendered(manifest.clone()).document())
        );
        assert_eq!(read_back_from(&machine), manifest);
        let drift = drift_of(&recording(manifest), &machine).await;
        assert!(drift.is_empty(), "{drift:?}");
    }
}

#[tokio::test]
async fn a_bare_run_after_an_apply_over_a_version_1_manifest_replays_both_labels() {
    let machine = FakeMachine::default();
    holding_a_version_1_manifest(&machine, "personal");
    let manifest = work_manifest_on(Host::Cloud);

    applied(manifest.clone(), &machine).await;
    let planned =
        PlannedRun::resolved::<Apply>(None, Vec::new(), &machine).expect("a recorded run");

    assert_eq!(planned.labels, manifest.labels);
}
