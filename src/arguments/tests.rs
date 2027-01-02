use super::*;
use {
    crate::{
        confirmation::{EnactTheChangeSet, ObtainTheNewerBuild, Operator, Question, Yes},
        currency::SelfReplacement,
        machine::{Batched, ContentDigest, ElevatedWork},
    },
    configuration::GitHubRepository,
};

fn parse(arguments: &[&str]) -> RunArguments {
    apply_arguments(arguments).run
}

fn plan_arguments(arguments: &[&str]) -> RunArguments {
    let parsed = Arguments::parsed_from(
        std::iter::once("dotfiles_configurator").chain(arguments.iter().copied()),
    )
    .unwrap();
    match parsed.task {
        Task::Plan(plan) => plan,
        Task::Apply(_) | Task::ElevatedBatch(_) => {
            panic!("the arguments named something other than plan")
        }
    }
}

fn apply_arguments(arguments: &[&str]) -> ApplyArguments {
    let parsed = Arguments::parsed_from(
        std::iter::once("dotfiles_configurator").chain(arguments.iter().copied()),
    )
    .unwrap();
    match parsed.task {
        Task::Apply(apply) => apply,
        Task::Plan(_) | Task::ElevatedBatch(_) => {
            panic!("the arguments named something other than apply")
        }
    }
}

fn sources_from(arguments: &[&str]) -> Vec<ConfigurationSource> {
    parse(arguments).sources
}

fn working_directory() -> AbsoluteDirectory {
    AbsoluteDirectory::of(std::env::current_dir().unwrap())
        .expect("the working directory is absolute")
}

fn under_the_working_directory(directory: &str) -> ConfigurationSource {
    ConfigurationSource::LocalDirectory(
        AbsoluteDirectory::of(std::env::current_dir().unwrap().join(directory))
            .expect("the working directory is absolute"),
    )
}

#[test]
fn naming_a_directory_reads_that_directory_under_the_working_directory_and_nothing_else() {
    assert_eq!(
        sources_from(&[
            "apply",
            "--machine",
            "personal",
            "--host",
            "workstation",
            "--source",
            "local:config"
        ]),
        vec![under_the_working_directory("config")]
    );
}

#[test]
fn sources_are_read_in_the_order_they_were_named() {
    assert_eq!(
        sources_from(&[
            "apply",
            "--machine",
            "personal",
            "--host",
            "workstation",
            "--source",
            "github:Alice/dotfiles/config",
            "--source",
            "local:config",
        ]),
        vec![
            ConfigurationSource::GitHubRepository {
                repository: GitHubRepository {
                    owner: github_owner::Owner::try_from("Alice").expect("an owner"),
                    repository: "dotfiles".into(),
                },
                directory: "config".to_owned(),
            },
            under_the_working_directory("config"),
        ]
    );
}

#[test]
fn a_source_whose_owner_github_would_not_name_is_refused() {
    let refusal =
        ConfigurationSource::named("github:Not An Owner/dotfiles/config", &working_directory())
            .unwrap_err();

    assert!(refusal.contains("\"Not An Owner\""), "{refusal}");
}

#[test]
fn a_github_source_naming_no_directory_is_refused() {
    let refusal =
        ConfigurationSource::named("github:Alice/dotfiles", &working_directory()).unwrap_err();

    assert!(refusal.contains("names no directory"), "{refusal}");
}

#[test]
fn a_source_of_a_kind_that_is_neither_local_nor_github_is_refused_by_that_kind() {
    let refusal = ConfigurationSource::named("gitlab:Alice/dotfiles/config", &working_directory())
        .unwrap_err();

    assert!(
        refusal.contains("\"gitlab\" is not a source kind"),
        "{refusal}"
    );
}

#[test]
fn a_windows_directory_keeps_the_colon_in_its_drive_letter() {
    let source = ConfigurationSource::named(
        "local:C:\\Repositories\\dotfiles\\config",
        &working_directory(),
    )
    .unwrap();

    assert!(
        source
            .to_string()
            .ends_with("C:\\Repositories\\dotfiles\\config"),
        "{source}"
    );
}

#[test]
fn a_source_naming_no_kind_is_rejected_with_the_shapes_it_expected() {
    let error = ConfigurationSource::named("config", &working_directory()).unwrap_err();

    assert!(
        error.contains("local:") && error.contains("github:"),
        "{error}"
    );
}

fn refusal_of(arguments: &[&str]) -> clap::error::ErrorKind {
    Arguments::parsed_from(
        std::iter::once("dotfiles_configurator").chain(arguments.iter().copied()),
    )
    .expect_err("the arguments were accepted")
    .kind()
}

fn flags_missing_from(arguments: &[&str]) -> Vec<String> {
    let refusal = Arguments::parsed_from(
        std::iter::once("dotfiles_configurator").chain(arguments.iter().copied()),
    )
    .expect_err("the arguments were accepted");
    match refusal.get(clap::error::ContextKind::InvalidArg) {
        Some(clap::error::ContextValue::Strings(missing)) => missing.clone(),
        other => panic!("no flag was named as missing, but {other:?}"),
    }
}

#[test]
fn the_machine_and_host_named_together_decide_which_configurations_apply() {
    assert_eq!(
        parse(&["apply", "--machine", "work", "--host", "cloud"]).labels,
        Some(Labels {
            class: MachineClass::Work,
            host: Host::Cloud,
        })
    );
}

#[test]
fn a_machine_named_without_its_host_is_refused_naming_the_flag_to_add() {
    assert_eq!(
        flags_missing_from(&["apply", "--machine", "work"]),
        ["--host <HOST>"]
    );
    assert_eq!(
        flags_missing_from(&["plan", "--machine", "personal"]),
        ["--host <HOST>"]
    );
}

#[test]
fn a_host_named_without_its_machine_is_refused_naming_the_flag_to_add() {
    assert_eq!(
        flags_missing_from(&["apply", "--host", "cloud"]),
        ["--machine <MACHINE>"]
    );
    assert_eq!(
        flags_missing_from(&["plan", "--host", "workstation"]),
        ["--machine <MACHINE>"]
    );
}

#[test]
fn the_host_has_no_short_flag() {
    assert_eq!(
        refusal_of(&["apply", "--machine", "work", "-h", "cloud"]),
        clap::error::ErrorKind::DisplayHelp
    );
}

#[test]
fn an_apply_naming_neither_a_machine_nor_a_source_leaves_both_to_the_record() {
    assert_eq!(
        parse(&["apply"]),
        RunArguments {
            labels: None,
            sources: Vec::new(),
        }
    );
}

#[test]
fn a_plan_naming_neither_a_machine_nor_a_source_leaves_both_to_the_record() {
    assert_eq!(
        plan_arguments(&["plan"]),
        RunArguments {
            labels: None,
            sources: Vec::new(),
        }
    );
}

#[test]
fn an_apply_not_answered_in_advance_is_asked_to_confirm() {
    assert!(!apply_arguments(&["apply", "--machine", "personal", "--host", "workstation"]).yes);
}

#[test]
fn an_apply_answered_in_advance_is_not_asked_to_confirm() {
    assert!(
        apply_arguments(&[
            "apply",
            "--machine",
            "personal",
            "--host",
            "workstation",
            "--yes"
        ])
        .yes
    );
}

fn successor_of(own_arguments: &[&str]) -> Vec<OsString> {
    successor_handed(own_arguments, &after_a_yes_to(EnactTheChangeSet::put_to))
}

fn after_a_yes_to<Asked>(put: impl Fn(&Operator) -> Option<Yes<Asked>>) -> Handover
where
    Handover: From<Yes<Asked>>,
{
    put(&Operator::AnsweredInAdvance)
        .map(Handover::from)
        .expect("an operator answering in advance says yes")
}

fn successor_handed(own_arguments: &[&str], handover: &Handover) -> Vec<OsString> {
    successor_arguments(
        own_arguments.iter().map(OsString::from),
        &apply_arguments(own_arguments),
        handover,
    )
}

fn parsed_successor_of(own_arguments: &[&str]) -> ApplyArguments {
    parsed(successor_of(own_arguments))
}

fn parsed(successor: Vec<OsString>) -> ApplyArguments {
    match Arguments::parsed_from(
        std::iter::once(OsString::from("dotfiles_configurator")).chain(successor),
    )
    .unwrap()
    .task
    {
        Task::Apply(apply) => apply,
        Task::Plan(_) | Task::ElevatedBatch(_) => {
            panic!("the successor was started for something other than to apply")
        }
    }
}

#[test]
fn the_build_that_replaced_a_run_is_started_with_the_arguments_that_run_was_given() {
    let successor = parsed_successor_of(&[
        "apply",
        "--machine",
        "work",
        "--host",
        "workstation",
        "--source",
        "local:config",
    ]);

    assert_eq!(
        successor.run,
        parse(&[
            "apply",
            "--machine",
            "work",
            "--host",
            "workstation",
            "--source",
            "local:config"
        ])
    );
}

#[test]
fn the_build_that_replaced_an_apply_naming_nothing_leaves_its_run_to_the_same_record() {
    assert_eq!(parsed_successor_of(&["apply"]).run, parse(&["apply"]));
}

#[test]
fn the_build_that_replaced_a_run_is_not_asked_to_confirm_the_change_set_again() {
    assert!(parsed_successor_of(&["apply", "--machine", "personal", "--host", "workstation"]).yes);
}

#[test]
fn a_run_answered_in_advance_hands_its_successor_the_answer_once() {
    let successor = successor_of(&[
        "apply",
        "--machine",
        "personal",
        "--host",
        "workstation",
        "--yes",
    ]);

    assert_eq!(
        successor
            .iter()
            .filter(|argument| *argument == "--yes")
            .count(),
        1,
        "{successor:?}"
    );
}

#[test]
fn the_build_that_replaced_a_run_may_not_replace_itself_again() {
    assert_eq!(
        parsed_successor_of(&["apply", "--machine", "personal", "--host", "workstation"])
            .self_replacement,
        SelfReplacement::Spent {
            replaced: this_build()
        }
    );
}

#[test]
fn a_build_obtained_to_read_a_newer_configuration_still_asks_to_enact_its_change_set() {
    assert!(
        !parsed(successor_handed(
            &["apply", "--machine", "personal", "--host", "workstation"],
            &after_a_yes_to(ObtainTheNewerBuild::put_to)
        ))
        .yes
    );
}

#[test]
fn a_build_obtained_to_read_a_newer_configuration_may_not_obtain_another() {
    assert_eq!(
        parsed(successor_handed(
            &["apply", "--machine", "personal", "--host", "workstation"],
            &after_a_yes_to(ObtainTheNewerBuild::put_to)
        ))
        .self_replacement,
        SelfReplacement::Spent {
            replaced: this_build()
        }
    );
}

#[test]
fn a_run_nothing_replaced_may_replace_itself() {
    assert_eq!(
        apply_arguments(&["apply", "--machine", "personal", "--host", "workstation"])
            .self_replacement,
        SelfReplacement::Available
    );
}

#[test]
fn a_plan_has_nothing_to_answer_in_advance_and_refuses_the_flag() {
    assert_eq!(
        refusal_of(&[
            "plan",
            "--machine",
            "personal",
            "--host",
            "workstation",
            "--yes"
        ]),
        clap::error::ErrorKind::UnknownArgument
    );
}

#[test]
fn an_elevated_batch_reads_back_the_entries_it_was_started_with() {
    let batch = ElevatedBatch {
        entries: vec![Batched {
            work: ElevatedWork::Installer {
                installer_path: PathBuf::from("SteamSetup.exe"),
                digest: ContentDigest::of(&b"Steam's installer"[..]).unwrap(),
            },
            carried: (),
        }],
    };
    let written = serde_json::to_string(&batch).unwrap();

    let parsed = Arguments::parsed_from([
        "dotfiles_configurator",
        elevation::ELEVATED_BATCH,
        &format!("--{}", elevation::BATCH),
        &written,
        &format!("--{}", elevation::RESULTS),
        "results.json",
    ])
    .unwrap();

    match parsed.task {
        Task::ElevatedBatch(arguments) => assert_eq!(arguments.batch, batch),
        Task::Plan(_) | Task::Apply(_) => panic!("the arguments named another subcommand"),
    }
}
