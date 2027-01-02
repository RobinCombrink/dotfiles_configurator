use crate::{declarations::on_a_workstation, fake_machine::FakeMachine};
use machine_manifest_document::MachineManifest;
use {
    configuration::{Host, Labels, MachineClass, RecordedSource},
    dotfiles_configurator::{
        configuration_source::ConfigurationSource,
        machine::ReadMachine,
        planned_run::{PlannedRun, ReplayingRun, UnrecordedRun},
        subcommand::{Apply, Plan},
    },
};

const SOURCE: &str = "github:Alice/configurations/config";

fn source() -> ConfigurationSource {
    recorded(SOURCE)
}

fn holding_a_manifest(machine: &FakeMachine, document: serde_json::Value) {
    machine.holds_text_file(
        &MachineManifest::path_within(machine.home_directory()),
        &document.to_string(),
    );
}

fn holding_a_version_2_manifest(machine: &FakeMachine, class: &str, host: &str) {
    holding_a_manifest(
        machine,
        serde_json::json!({
            "version": 2,
            "labels": { "class": class, "host": host },
            "configuration_sources": [SOURCE],
            "repositories_root": machine.home_directory().join("Repositories"),
            "estates": ["personal"],
            "slots_per_bank": 2,
        }),
    );
}

pub fn holding_a_version_1_manifest(machine: &FakeMachine, class: &str) {
    holding_a_manifest(
        machine,
        serde_json::json!({
            "machine": {
                "repositories_directory_path":
                    machine.home_directory().join("Repositories").join("Personal"),
                "estates": {},
                "class": class,
                "configuration_sources": [SOURCE],
            }
        }),
    );
}

#[test]
fn a_bare_run_replays_both_labels_a_version_2_manifest_records() {
    let machine = FakeMachine::default();
    holding_a_version_2_manifest(&machine, "work", "cloud");

    let planned =
        PlannedRun::resolved::<Apply>(None, Vec::new(), &machine).expect("a recorded run");

    assert_eq!(
        planned,
        PlannedRun {
            labels: Labels {
                class: MachineClass::Work,
                host: Host::Cloud,
            },
            sources: vec![source()],
        }
    );
}

fn recorded(source: &str) -> ConfigurationSource {
    ConfigurationSource::of_recorded(&RecordedSource::from(source.to_owned()))
        .expect("a source written in full")
}

#[test]
fn a_plan_naming_no_machine_plans_the_class_and_the_sources_the_last_apply_recorded() {
    let machine = FakeMachine::default();
    holding_a_version_2_manifest(&machine, "work", "workstation");

    let planned = PlannedRun::resolved::<Plan>(None, Vec::new(), &machine).expect("a recorded run");

    assert_eq!(
        planned,
        PlannedRun {
            labels: on_a_workstation(MachineClass::Work),
            sources: vec![source()],
        }
    );
}

#[test]
fn a_plan_naming_no_machine_on_a_machine_no_apply_has_recorded_is_refused_naming_the_manifest() {
    let machine = FakeMachine::default();
    machine.forget_the_machine_manifest();

    let refusal = PlannedRun::resolved::<Plan>(None, Vec::new(), &machine)
        .expect_err("nothing recorded the run");

    let UnrecordedRun::NoManifest { manifest, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(
        manifest,
        MachineManifest::path_within(machine.home_directory())
    );
}

#[test]
fn a_plan_naming_no_machine_is_refused_by_a_manifest_recording_no_run() {
    let machine = FakeMachine::default();
    holding_a_manifest(
        &machine,
        serde_json::json!({
            "machine": {
                "repositories_directory_path":
                    machine.home_directory().join("Repositories").join("Personal"),
                "estates": {},
            }
        }),
    );

    let refusal = PlannedRun::resolved::<Plan>(None, Vec::new(), &machine)
        .expect_err("the manifest records no run");

    let UnrecordedRun::NoRecordedRun { manifest, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(
        manifest,
        MachineManifest::path_within(machine.home_directory())
    );
}

#[test]
fn a_machine_named_outright_is_planned_from_the_default_source_whatever_the_last_apply_recorded() {
    let machine = FakeMachine::default();
    holding_a_version_2_manifest(&machine, "work", "workstation");
    let named = on_a_workstation(MachineClass::Personal);

    let planned =
        PlannedRun::resolved::<Plan>(Some(named), Vec::new(), &machine).expect("a named run");

    assert_eq!(
        planned,
        PlannedRun {
            labels: named,
            sources: vec![recorded("github:RobinCombrink/dotfiles/config")],
        }
    );
}

#[test]
fn a_source_named_beside_no_machine_replaces_the_recorded_sources_and_keeps_the_recorded_class() {
    let machine = FakeMachine::default();
    holding_a_version_2_manifest(&machine, "work", "workstation");
    let named = recorded("github:Alice/dotfiles/config");

    let planned = PlannedRun::resolved::<Plan>(None, vec![named.clone()], &machine)
        .expect("a run replaying the recorded class");

    assert_eq!(
        planned,
        PlannedRun {
            labels: on_a_workstation(MachineClass::Work),
            sources: vec![named],
        }
    );
}

#[test]
fn a_bare_run_on_a_version_1_manifest_reads_its_host_as_a_workstation() {
    let machine = FakeMachine::default();
    holding_a_version_1_manifest(&machine, "personal");

    let planned = PlannedRun::resolved::<Plan>(None, Vec::new(), &machine).expect("a recorded run");

    assert_eq!(planned.labels, on_a_workstation(MachineClass::Personal));
}

#[test]
fn labels_named_together_are_used_over_the_ones_recorded() {
    let machine = FakeMachine::default();
    holding_a_version_2_manifest(&machine, "work", "cloud");
    let named = on_a_workstation(MachineClass::Personal);

    let planned =
        PlannedRun::resolved::<Apply>(Some(named), Vec::new(), &machine).expect("a named run");

    assert_eq!(planned.labels, named);
}

#[test]
fn a_bare_run_on_a_machine_holding_no_manifest_is_refused_for_want_of_one() {
    let machine = FakeMachine::default();
    machine.forget_the_machine_manifest();

    let refusal = PlannedRun::resolved::<Apply>(None, Vec::new(), &machine)
        .expect_err("nothing recorded the run");

    let UnrecordedRun::NoManifest { run, manifest } = refusal else {
        panic!("expected the manifest to be missing, got {refusal:?}");
    };
    assert_eq!(run, ReplayingRun::Apply);
    assert_eq!(
        manifest,
        MachineManifest::path_within(machine.home_directory())
    );
}
