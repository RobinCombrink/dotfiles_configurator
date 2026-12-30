use {
    crate::{
        declarations::{Reporting, declaring},
        fake_machine::FakeMachine,
    },
    dotfiles_configurator::{
        configuration::{DartPackage, DartReference, DartSource, Package, Resource},
        convergence::{ChangeSet, plan},
        machine::ReadMachine,
        reporting::RunKind,
    },
};

fn dart_package(name: &str) -> Resource {
    Resource::Package(Package::Dart(DartPackage {
        name: name.into(),
        source: DartSource::Git {
            url: "https://github.com/Alice/dotfiles.git".into(),
            path: format!("tools/{name}").as_str().into(),
            reference: DartReference::from("main"),
        },
    }))
}

async fn planned(resources: Vec<Resource>, machine: &FakeMachine) -> ChangeSet {
    plan(
        &declaring(resources, Vec::new()),
        machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect("a plan")
    .0
}

#[tokio::test]
async fn a_plan_of_several_dart_packages_lists_the_pub_cache_once() {
    let machine = FakeMachine::default();
    machine.hold_user_search_path_entry(machine.dart_locations().binaries());
    let names = ["findings", "ledger", "notes"];

    let change_set = planned(names.map(dart_package).to_vec(), &machine).await;

    let packages_changed = change_set
        .changes
        .iter()
        .filter(|change| {
            names
                .iter()
                .any(|name| change.resource.to_string().contains(name))
        })
        .count();
    assert_eq!(packages_changed, names.len());
    assert_eq!(machine.dart_mirror_listings(), 1);
}

#[tokio::test]
async fn a_plan_of_no_dart_package_leaves_the_pub_cache_unlisted() {
    let machine = FakeMachine::default();

    planned(Vec::new(), &machine).await;

    assert_eq!(machine.dart_mirror_listings(), 0);
}
