#![allow(clippy::disallowed_macros)]

#[path = "common/declarations.rs"]
mod declarations;
#[path = "common/fake_machine.rs"]
mod fake_machine;

use {
    declarations::{Reporting, declaring},
    dotfiles_configurator::{
        configuration::{
            CargoPackage, CargoSource, CrateName, CrateVersion, Notice, Package, PackageCurrency,
            Resource,
        },
        confirmation::Operator,
        convergence::{ApplyOutcome, Enactment, apply::apply},
        currency::SelfReplacement,
        machine::ReadMachine,
        reporting::RunKind,
    },
    fake_machine::FakeMachine,
    std::path::PathBuf,
};

const CRATE: &str = "ripgrep";

fn version() -> CrateVersion {
    CrateVersion::try_from("14.1.0").expect("a version")
}

fn ripgrep_from_the_registry() -> Resource {
    Resource::Package(Package::Cargo(CargoPackage {
        crate_name: CrateName::from(CRATE),
        source: CargoSource::Registry {
            version: PackageCurrency::Exactly(version()),
        },
    }))
}

async fn applying(machine: &FakeMachine) -> ApplyOutcome {
    let reporting = Reporting::opening(RunKind::Apply);
    let desired_state = declaring(vec![ripgrep_from_the_registry()], Vec::new());

    let enactment = apply(
        &desired_state,
        machine,
        reporting.report(),
        &Operator::AnsweredInAdvance,
        &SelfReplacement::Available,
    )
    .await
    .unwrap();

    match enactment {
        Enactment::Enacted(outcome) => *outcome,
        Enactment::Declined | Enactment::ReplacedItself => {
            panic!("the apply did not enact its change set")
        }
    }
}

fn superseded_images_named(outcome: &ApplyOutcome) -> Vec<PathBuf> {
    outcome
        .notices
        .iter()
        .filter_map(|notice| match notice {
            Notice::SupersededImage(path) => Some(path.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn an_apply_that_replaced_a_running_binary_names_the_image_still_running_in_its_closing() {
    let machine = FakeMachine::default();
    machine.publish_crate(&CrateName::from(CRATE), &version());
    machine.execute_binary(CRATE);

    let outcome = applying(&machine).await;

    let surviving = machine.superseded_images();
    assert_eq!(surviving.len(), 1, "{surviving:?}");
    assert_eq!(superseded_images_named(&outcome), surviving);
}

#[tokio::test]
async fn an_apply_that_left_no_replaced_binary_running_names_no_image_in_its_closing() {
    let machine = FakeMachine::default();
    machine.publish_crate(&CrateName::from(CRATE), &version());

    let outcome = applying(&machine).await;

    assert!(outcome.is_converged(), "{outcome:?}");
    assert_eq!(superseded_images_named(&outcome), Vec::<PathBuf>::new());
}
