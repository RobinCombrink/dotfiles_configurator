#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use dotfiles_configurator::{
    configuration::{Host, Labels, MachineClass, RecordedSource},
    configuration_source::ConfigurationSource,
    machine::ReadMachine,
    planned_run::{PlannedRun, ResolvingRun},
};
use fake_machine::FakeMachine;
use machine_manifest_document::MachineManifest;

const SOURCE: &str = "github:Alice/configurations/config";

fn source() -> ConfigurationSource {
    ConfigurationSource::of_recorded(&RecordedSource::from(SOURCE.to_owned()))
        .expect("a source written in full")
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

fn holding_a_version_1_manifest(machine: &FakeMachine, class: &str) {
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

    let planned = PlannedRun::resolved(ResolvingRun::Apply, None, Vec::new(), &machine)
        .expect("a recorded run");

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

#[test]
fn a_bare_run_on_a_version_1_manifest_reads_its_host_as_a_workstation() {
    let machine = FakeMachine::default();
    holding_a_version_1_manifest(&machine, "personal");

    let planned = PlannedRun::resolved(ResolvingRun::Plan, None, Vec::new(), &machine)
        .expect("a recorded run");

    assert_eq!(
        planned.labels,
        Labels {
            class: MachineClass::Personal,
            host: Host::Workstation,
        }
    );
}

#[test]
fn labels_named_together_are_used_over_the_ones_recorded() {
    let machine = FakeMachine::default();
    holding_a_version_2_manifest(&machine, "work", "cloud");
    let named = Labels {
        class: MachineClass::Personal,
        host: Host::Workstation,
    };

    let planned = PlannedRun::resolved(ResolvingRun::Apply, Some(named), Vec::new(), &machine)
        .expect("a named run");

    assert_eq!(planned.labels, named);
}

#[test]
fn a_bare_run_with_no_manifest_asks_for_the_machine_and_host_together() {
    let machine = FakeMachine::default();
    machine.forget_the_machine_manifest();

    let refusal = PlannedRun::resolved(ResolvingRun::Apply, None, Vec::new(), &machine)
        .expect_err("nothing recorded the run");

    let said = refusal.to_string();
    assert!(said.contains("--machine and --host together"), "{said}");
}
