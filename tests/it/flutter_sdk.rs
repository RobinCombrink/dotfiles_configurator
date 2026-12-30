use {
    crate::{
        declarations::{Reporting, declaring, enacted},
        fake_machine::{
            FVM_CANNOT_REACH_THE_RELEASE_LIST, FakeMachine, SetUp, Step, fvm_default_link,
            fvm_version_directory,
        },
    },
    dotfiles_configurator::{
        configuration::{
            FlutterSdkPackage, FlutterVersion, Package, PackageCurrency, Requirement, Resource,
            Tool, UvToolName, UvToolPackage, UvToolVersion,
        },
        convergence::{
            ApplyOutcome, ChangeSet, DriftReason, Impediment, UnreadableReason, plan,
            source_reading::ReadFailure,
        },
        ending::Convergence,
        machine::{
            CommandOutput, Exited, ReadInvocation,
            fvm_reading::{FlutterDrift, FlutterInUse, WantedFlutter},
        },
        reporting::RunKind,
    },
    std::path::PathBuf,
};

// 2026-12-30: the answers of `fvm api releases --compress --limit 1 --filter-channel stable`,
// `fvm api list --compress --skip-size-calculation` and `fvm api context --compress`, with the
// home directory and the projects replaced. fvm 4.4.1 on Windows 11.
const RECORDED_RELEASES: &str = include_str!("../fixtures/fvm_4_4_1_api_releases.json");
const RECORDED_LIST: &str = include_str!("../fixtures/fvm_4_4_1_api_list.json");
const RECORDED_CONTEXT: &str = include_str!("../fixtures/fvm_4_4_1_api_context.json");
const RECORDED_DEFAULT_LINK: &str = r"C:\Users\Alice\fvm\default";
const RECORDED_DIRECTORY_OF_3_50_1: &str = r"C:\Users\Alice\fvm\versions\3.50.1";

fn version(stated: &str) -> FlutterVersion {
    FlutterVersion::try_from(stated).expect("a release of the Flutter SDK")
}

fn kept_at(version: PackageCurrency<FlutterVersion>) -> Resource {
    Resource::Package(Package::Fvm(FlutterSdkPackage { version }))
}

fn kept_at_newest() -> Resource {
    kept_at(PackageCurrency::Latest)
}

fn pinned_to(stated: &str) -> Resource {
    kept_at(PackageCurrency::Exactly(version(stated)))
}

fn using_with_newest(in_use: &str, newest: &str) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.use_flutter(in_use);
    machine.release_flutter(&version(newest));
    machine
}

async fn planned(machine: &FakeMachine, declared: Resource) -> ChangeSet {
    let reporting = Reporting::opening(RunKind::Plan);
    let (change_set, _) = plan(
        &declaring(vec![declared], Vec::new()),
        machine,
        reporting.report(),
    )
    .await
    .expect("a plan");
    change_set
}

async fn applied(machine: &FakeMachine, declared: Vec<Resource>) -> ApplyOutcome {
    let reporting = Reporting::opening(RunKind::Apply);
    enacted(&declaring(declared, Vec::new()), machine, &reporting).await
}

fn drift_in(change_set: &ChangeSet) -> &FlutterDrift {
    let [change] = change_set.changes.as_slice() else {
        panic!("{:?}", change_set.changes);
    };
    let DriftReason::Flutter(drift) = &change.reason else {
        panic!("{:?}", change.reason);
    };
    drift
}

fn impediment_in(change_set: &ChangeSet) -> &Impediment {
    let [blocked] = change_set.blocked.as_slice() else {
        panic!("{:?}", change_set.blocked);
    };
    &blocked.impediment
}

fn in_use(drift: &FlutterDrift) -> &str {
    let FlutterInUse::Installation(installation) = &drift.in_use else {
        panic!("{:?}", drift.in_use);
    };
    &installation.name
}

#[tokio::test]
async fn applying_on_a_machine_without_flutter_puts_the_newest_stable_release_in_use() {
    let machine = FakeMachine::default();
    machine.release_flutter(&version("3.50.4"));

    let outcome = applied(&machine, vec![kept_at_newest()]).await;

    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    assert_eq!(machine.flutter_installations(), ["3.50.4"]);
    assert_eq!(
        machine.flutter_in_use(),
        Some(fvm_version_directory("3.50.4"))
    );
}

#[tokio::test]
async fn a_plan_names_the_version_in_use_and_the_newer_one_and_changes_nothing() {
    let machine = using_with_newest("3.50.0", "3.50.4");
    let before = machine.fingerprint();

    let change_set = planned(&machine, kept_at_newest()).await;

    let drift = drift_in(&change_set);
    assert_eq!(in_use(drift), "3.50.0");
    assert_eq!(drift.wanted, WantedFlutter::NewestStable(version("3.50.4")));
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn an_install_that_fails_is_reported_in_fvms_words_and_leaves_the_version_in_use() {
    let machine = using_with_newest("3.50.0", "3.50.4");
    machine.refuse_flutter_installs(CommandOutput {
        exited: Exited::Code(1),
        standard_output: "Failed to install 3.50.4".to_owned(),
        standard_error: "fatal: unable to access the repository".to_owned(),
    });

    let outcome = applied(&machine, vec![kept_at_newest()]).await;

    let [failure] = outcome.work.failed.as_slice() else {
        panic!("{:?}", outcome.work.failed);
    };
    let reason = format!("{:?}", failure.reason);
    assert!(
        reason.contains("Failed to install 3.50.4")
            && reason.contains("fatal: unable to access the repository"),
        "{reason}"
    );
    assert_eq!(
        machine.flutter_in_use(),
        Some(fvm_version_directory("3.50.0"))
    );
}

#[tokio::test]
async fn an_apply_keeps_every_version_already_installed() {
    let machine = using_with_newest("3.50.0", "3.50.4");
    machine.install_flutter("3.44.8", SetUp::Finished);

    applied(&machine, vec![kept_at_newest()]).await;

    assert_eq!(
        machine.flutter_installations(),
        ["3.44.8", "3.50.0", "3.50.4"]
    );
    assert_eq!(machine.flutter_installs(), [version("3.50.4")]);
}

#[tokio::test]
async fn a_newest_release_fvm_cannot_name_leaves_flutter_unassessed_while_the_rest_converge() {
    let machine = FakeMachine::default();
    machine.use_flutter("3.50.0");
    let ruff = UvToolName::from("ruff");
    let newest_ruff = UvToolVersion::from("0.6.0".to_owned());
    machine.publish_uv_tool(&ruff, &newest_ruff);

    let outcome = applied(
        &machine,
        vec![
            kept_at_newest(),
            Resource::Package(Package::UvTool(UvToolPackage {
                name: ruff.clone(),
                python: None,
                version: PackageCurrency::Latest,
            })),
        ],
    )
    .await;

    let [blocked] = outcome.left.blocked.as_slice() else {
        panic!("{:?}", outcome.left.blocked);
    };
    let reason = blocked.impediment.to_string();
    assert!(
        reason.contains(FVM_CANNOT_REACH_THE_RELEASE_LIST),
        "{reason}"
    );
    assert_eq!(machine.uv_tool_version(&ruff), Some(newest_ruff));
    assert_eq!(
        machine.flutter_in_use(),
        Some(fvm_version_directory("3.50.0"))
    );
}

#[tokio::test]
async fn the_newest_stable_release_in_use_and_set_up_is_converged() {
    let machine = using_with_newest("3.50.4", "3.50.4");

    let change_set = planned(&machine, kept_at_newest()).await;

    assert!(change_set.is_converged(), "{change_set:?}");
}

#[tokio::test]
async fn a_declared_version_older_than_the_one_in_use_is_put_in_use() {
    let machine = using_with_newest("3.50.4", "3.50.4");

    let outcome = applied(&machine, vec![pinned_to("3.44.8")]).await;

    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    assert_eq!(
        machine.flutter_in_use(),
        Some(fvm_version_directory("3.44.8"))
    );
}

#[tokio::test]
async fn a_declared_version_in_use_is_converged_without_asking_for_the_newest() {
    let machine = FakeMachine::default();
    machine.use_flutter("3.44.8");

    let change_set = planned(&machine, pinned_to("3.44.8")).await;

    assert!(change_set.is_converged(), "{change_set:?}");
    assert_eq!(
        machine.times_read(&ReadInvocation::FvmNewestStableRelease),
        0
    );
}

#[tokio::test]
async fn an_installed_version_nothing_leads_to_is_put_in_use() {
    let machine = FakeMachine::default();
    machine.install_flutter("3.44.8", SetUp::Finished);

    let change_set = planned(&machine, pinned_to("3.44.8")).await;
    assert_eq!(drift_in(&change_set).in_use, FlutterInUse::Nothing);

    let outcome = applied(&machine, vec![pinned_to("3.44.8")]).await;
    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    assert_eq!(
        machine.flutter_in_use(),
        Some(fvm_version_directory("3.44.8"))
    );
}

#[tokio::test]
async fn a_wanted_version_in_use_but_not_set_up_is_set_up() {
    let machine = FakeMachine::default();
    machine.use_flutter("3.44.8");
    machine.install_flutter("3.44.8", SetUp::Unfinished);

    let change_set = planned(&machine, pinned_to("3.44.8")).await;
    let FlutterInUse::Installation(installation) = &drift_in(&change_set).in_use else {
        panic!("{change_set:?}");
    };
    assert_eq!(installation.name, "3.44.8");
    assert!(!installation.is_set_up, "{installation:?}");

    let outcome = applied(&machine, vec![pinned_to("3.44.8")]).await;
    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
}

#[tokio::test]
async fn the_folder_of_a_channel_in_use_is_not_the_release_it_holds() {
    let machine = using_with_newest("stable", "3.50.4");
    machine.answer_reading_with(
        ReadInvocation::FvmInstalledVersions,
        CommandOutput {
            exited: Exited::Code(0),
            standard_output: serde_json::json!({ "versions": [{
                "name": "stable",
                "directory": fvm_version_directory("stable"),
                "flutterSdkVersion": "3.50.4",
                "isSetup": true,
            }] })
            .to_string(),
            standard_error: String::new(),
        },
    );

    let change_set = planned(&machine, kept_at_newest()).await;

    let drift = drift_in(&change_set);
    assert_eq!(in_use(drift), "stable");
}

#[tokio::test]
async fn a_default_link_leading_where_fvm_lists_no_version_is_named_as_it_leads() {
    let machine = FakeMachine::default();
    machine.release_flutter(&version("3.50.4"));
    let elsewhere = PathBuf::from("/elsewhere/flutter");
    machine.add_link(fvm_default_link(), elsewhere.clone());

    let change_set = planned(&machine, kept_at_newest()).await;

    assert_eq!(
        drift_in(&change_set).in_use,
        FlutterInUse::Elsewhere(elsewhere)
    );
}

#[tokio::test]
async fn a_link_fvm_is_refused_fails_the_package_without_asking_for_elevation() {
    let machine = using_with_newest("3.50.0", "3.50.4");
    machine.refuse_flutter_global(CommandOutput {
        exited: Exited::Code(77),
        standard_output: "Requires administrator privileges to run this command.".to_owned(),
        standard_error: String::new(),
    });

    let outcome = applied(&machine, vec![kept_at_newest()]).await;

    let [failure] = outcome.work.failed.as_slice() else {
        panic!("{:?}", outcome.work.failed);
    };
    let reason = format!("{:?}", failure.reason);
    assert!(
        reason.contains("Requires administrator privileges to run this command."),
        "{reason}"
    );
    assert!(outcome.work.held.is_empty(), "{:?}", outcome.work.held);
    assert_eq!(machine.elevation_prompts(), 0);
}

#[tokio::test]
async fn flutter_waits_on_whichever_of_fvm_and_git_is_absent() {
    for absent in [Tool::Fvm, Tool::Git] {
        let machine = using_with_newest("3.50.0", "3.50.4");
        machine.remove_tool(absent);

        let change_set = planned(&machine, kept_at_newest()).await;

        let Impediment::Absent(Requirement::Tool(missing)) = impediment_in(&change_set) else {
            panic!("{change_set:?}");
        };
        assert_eq!(*missing, absent);
    }
}

#[tokio::test]
async fn an_answer_of_fvms_that_cannot_be_decoded_leaves_flutter_unassessed_naming_it() {
    for asked in [
        ReadInvocation::FvmNewestStableRelease,
        ReadInvocation::FvmInstalledVersions,
        ReadInvocation::FvmContext,
    ] {
        let machine = using_with_newest("3.50.0", "3.50.4");
        machine.answer_reading_with(
            asked.clone(),
            CommandOutput {
                exited: Exited::Code(0),
                standard_output: "{}".to_owned(),
                standard_error: String::new(),
            },
        );

        let change_set = planned(&machine, kept_at_newest()).await;

        let Impediment::ActualStateUnreadable(UnreadableReason::ReadFailed(ReadFailure::Fvm(
            failure,
        ))) = impediment_in(&change_set)
        else {
            panic!("{change_set:?}");
        };
        assert_eq!(failure.invocation, asked);
    }
}

fn answering_as_fvm_answered(machine: &FakeMachine) {
    for (invocation, answer) in [
        (ReadInvocation::FvmNewestStableRelease, RECORDED_RELEASES),
        (ReadInvocation::FvmInstalledVersions, RECORDED_LIST),
        (ReadInvocation::FvmContext, RECORDED_CONTEXT),
    ] {
        machine.answer_reading_with(
            invocation,
            CommandOutput {
                exited: Exited::Code(0),
                standard_output: answer.to_owned(),
                standard_error: String::new(),
            },
        );
    }
    machine.add_link(
        PathBuf::from(RECORDED_DEFAULT_LINK),
        PathBuf::from(RECORDED_DIRECTORY_OF_3_50_1),
    );
}

#[tokio::test]
async fn fvms_recorded_answers_name_the_version_in_use_and_the_newest_stable_release() {
    let machine = FakeMachine::default();
    answering_as_fvm_answered(&machine);

    let change_set = planned(&machine, kept_at_newest()).await;

    let drift = drift_in(&change_set);
    assert_eq!(in_use(drift), "3.50.1");
    assert_eq!(drift.wanted, WantedFlutter::NewestStable(version("3.50.4")));
}

#[tokio::test]
async fn fvms_recorded_answers_show_a_version_in_use_and_set_up_as_converged() {
    let machine = FakeMachine::default();
    answering_as_fvm_answered(&machine);

    let change_set = planned(&machine, pinned_to("3.50.1")).await;

    assert!(change_set.is_converged(), "{change_set:?}");
}

#[tokio::test]
async fn flutter_is_installed_alongside_what_another_manager_installs() {
    let machine = FakeMachine::default();
    machine.release_flutter(&version("3.50.4"));
    let ruff = UvToolName::from("ruff");
    machine.publish_uv_tool(&ruff, &UvToolVersion::from("0.6.0".to_owned()));

    applied(
        &machine,
        vec![
            kept_at_newest(),
            Resource::Package(Package::UvTool(UvToolPackage {
                name: ruff,
                python: None,
                version: PackageCurrency::Latest,
            })),
        ],
    )
    .await;

    let journal = machine.journal();
    let position = |step: Step| {
        journal
            .iter()
            .position(|written| *written == step)
            .unwrap_or_else(|| panic!("{step:?} is not in {journal:#?}"))
    };
    let began = |work: &str| position(Step::Began(work.to_owned()));
    let ended = |work: &str| position(Step::Ended(work.to_owned()));
    assert!(
        began("fvm install 3.50.4") < ended("uv ruff")
            && began("uv ruff") < ended("fvm install 3.50.4"),
        "{journal:#?}"
    );
}
