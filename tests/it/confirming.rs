use {
    crate::{
        declarations::{
            A_NEWER_CONFIGURATOR, Reporting, a_configuration_a_generation_behind,
            declared_application, declaring, linked_under_home, migrated_configuration_path,
            neovim, read_out_of_the_dotfiles_repository, symlink_from_the_dotfiles_repository,
            write_configurations,
        },
        fake_machine::{
            CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED, FakeMachine,
            dotfiles_repository_path, repositories_root,
        },
    },
    configuration::{BUILD_GENERATION, Host, Labels, MachineClass, Version},
    dotfiles_configurator::{
        configuration_source::AbsoluteDirectory,
        confirmation::{Confirm, Confirmation, Operator},
        convergence::{Enactment, apply::apply},
        currency::SelfReplacement,
        desired_state::{ChangeSetResource, DesiredState},
        ending::Convergence,
        machine::ReadMachine,
        newer_build::{Loaded, StillUnreadable, load_after_updating_if_it_must},
        pinned_source::PinnedSource,
        prerequisite::SigningIn,
        reporting::{Reported, RunKind},
    },
    std::{cell::Cell, path::PathBuf},
};

#[derive(Debug)]
struct Answering {
    answer: Answer,
    questions_put: Cell<usize>,
}

#[derive(Debug)]
enum Answer {
    InAdvance,
    Alice(Confirmation),
}

impl Answering {
    fn of(answer: Answer) -> Self {
        Self {
            answer,
            questions_put: Cell::new(0),
        }
    }

    fn confirming() -> Self {
        Self::of(Answer::Alice(Confirmation::Proceed))
    }

    fn declining() -> Self {
        Self::of(Answer::Alice(Confirmation::Declined))
    }

    fn in_advance() -> Self {
        Self::of(Answer::InAdvance)
    }
}

impl Confirm for Answering {
    fn confirmation(&self, question: &str) -> Confirmation {
        self.questions_put.set(self.questions_put.get() + 1);

        match &self.answer {
            Answer::InAdvance => Operator::AnsweredInAdvance.confirmation(question),
            Answer::Alice(confirmation) => *confirmation,
        }
    }
}

fn neovim_declared() -> DesiredState {
    declaring(vec![declared_application("Neovim")], Vec::new())
}

fn neovim_declared_beside_a_waiting_rewrite() -> DesiredState {
    neovim_declared().also_reporting(vec![a_configuration_a_generation_behind()], Vec::new())
}

fn machine_holding_neovim() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.install_application(&neovim());
    machine
}

async fn applied(
    machine: &FakeMachine,
    desired_state: &DesiredState,
    operator: &Answering,
    reporting: &Reporting,
) -> Enactment {
    apply(
        reporting.alone(),
        desired_state,
        machine,
        reporting.report(),
        operator,
        &SigningIn::none(),
        &SelfReplacement::Available,
    )
    .await
    .expect("an apply that runs")
}

async fn applying(
    machine: &FakeMachine,
    desired_state: &DesiredState,
    operator: &Answering,
) -> Enactment {
    applied(
        machine,
        desired_state,
        operator,
        &Reporting::opening(RunKind::Apply),
    )
    .await
}

fn convergence_of(enactment: &Enactment) -> Convergence {
    let Enactment::Enacted(outcome) = enactment else {
        panic!("{enactment:?}");
    };
    outcome.convergence()
}

fn was_declined(enactment: &Enactment) -> bool {
    matches!(enactment, Enactment::Declined(_))
}

#[track_caller]
fn assert_neovim_is_proposed_before_it_is_converged(logged: &[Reported]) {
    let is_neovim = |resource: &ChangeSetResource| resource.name() == "Neovim";
    let proposed = logged.iter().position(|reported| {
        matches!(reported, Reported::Proposed(change_set)
            if change_set.changes.iter().any(|change| is_neovim(&change.resource)))
    });
    let converged = logged.iter().position(
        |reported| matches!(reported, Reported::Converged(resource) if is_neovim(resource)),
    );

    assert!(proposed.is_some() && converged.is_some(), "{logged:?}");
    assert!(proposed < converged, "{logged:?}");
}

#[tokio::test]
async fn the_change_set_is_shown_before_the_first_resource_is_converged() {
    let reporting = Reporting::opening(RunKind::Apply);

    applied(
        &FakeMachine::default(),
        &neovim_declared(),
        &Answering::confirming(),
        &reporting,
    )
    .await;

    assert_neovim_is_proposed_before_it_is_converged(&reporting.logged());
}

#[tokio::test]
async fn confirming_enacts_the_change_set_that_was_shown() {
    let machine = FakeMachine::default();

    let enactment = applying(&machine, &neovim_declared(), &Answering::confirming()).await;

    assert!(machine.application_is_installed(&neovim()));
    assert_eq!(convergence_of(&enactment), Convergence::Converged);
}

#[tokio::test]
async fn declining_leaves_the_machine_as_it_was() {
    let machine = FakeMachine::default();
    let before = machine.fingerprint();

    let enactment = applying(&machine, &neovim_declared(), &Answering::declining()).await;

    assert!(was_declined(&enactment), "{enactment:?}");
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn a_machine_with_nothing_to_enact_is_asked_nothing() {
    let alice = Answering::confirming();

    let enactment = applying(&machine_holding_neovim(), &neovim_declared(), &alice).await;

    assert_eq!(alice.questions_put.get(), 0);
    assert_eq!(convergence_of(&enactment), Convergence::Converged);
}

#[tokio::test]
async fn a_configuration_waiting_to_be_rewritten_is_asked_about_even_with_no_drift() {
    let alice = Answering::confirming();

    applying(
        &machine_holding_neovim(),
        &neovim_declared_beside_a_waiting_rewrite(),
        &alice,
    )
    .await;

    assert_eq!(alice.questions_put.get(), 1);
}

#[tokio::test]
async fn confirming_rewrites_the_configuration_that_was_waiting_to_be_rewritten() {
    let machine = FakeMachine::default();

    applying(
        &machine,
        &neovim_declared_beside_a_waiting_rewrite(),
        &Answering::confirming(),
    )
    .await;

    assert!(machine.path_exists(&migrated_configuration_path()));
}

#[tokio::test]
async fn declining_rewrites_no_configuration_forward() {
    let machine = FakeMachine::default();

    let enactment = applying(
        &machine,
        &neovim_declared_beside_a_waiting_rewrite(),
        &Answering::declining(),
    )
    .await;

    assert!(was_declined(&enactment), "{enactment:?}");
    assert!(!machine.path_exists(&migrated_configuration_path()));
}

#[tokio::test]
async fn a_resource_that_becomes_ready_after_the_first_pass_is_not_asked_about_again() {
    let machine = FakeMachine::default();
    machine.repository_holds(PathBuf::from("gitconfig/.gitconfig"));
    let alice = Answering::confirming();

    applying(
        &machine,
        &read_out_of_the_dotfiles_repository(
            vec![symlink_from_the_dotfiles_repository(
                "gitconfig/.gitconfig",
                ".gitconfig",
            )],
            Vec::new(),
            Vec::new(),
        ),
        &alice,
    )
    .await;

    assert_eq!(
        linked_under_home(&machine, ".gitconfig"),
        Some(dotfiles_repository_path().join("gitconfig/.gitconfig"))
    );
    assert_eq!(alice.questions_put.get(), 1);
}

#[tokio::test]
async fn an_answer_given_in_advance_is_still_shown_the_change_set() {
    let reporting = Reporting::opening(RunKind::Apply);

    applied(
        &FakeMachine::default(),
        &neovim_declared(),
        &Answering::in_advance(),
        &reporting,
    )
    .await;

    assert_neovim_is_proposed_before_it_is_converged(&reporting.logged());
}

#[tokio::test]
async fn an_answer_given_in_advance_answers_the_one_question_the_run_asks() {
    let machine = FakeMachine::default();
    let in_advance = Answering::in_advance();

    applying(&machine, &neovim_declared(), &in_advance).await;

    assert_eq!(in_advance.questions_put.get(), 1);
    assert!(machine.application_is_installed(&neovim()));
}

#[tokio::test]
async fn a_run_answered_in_advance_with_nothing_to_enact_asks_nothing() {
    let in_advance = Answering::in_advance();

    applying(&machine_holding_neovim(), &neovim_declared(), &in_advance).await;

    assert_eq!(in_advance.questions_put.get(), 0);
}

fn machine_behind_a_newer_configurator() -> FakeMachine {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator(A_NEWER_CONFIGURATOR);
    machine
}

async fn loading_a_configuration_beyond_this_build(
    machine: &FakeMachine,
    operator: &Answering,
    self_replacement: &SelfReplacement,
) -> anyhow::Result<Loaded> {
    let checkouts = tempfile::tempdir().expect("a directory to write checkouts into");
    let beyond_this_build = serde_json::json!({
        "version": BUILD_GENERATION.stepped_by(1).to_string(),
        "applies_to": {},
        "resources": [],
    });
    let directory = write_configurations(checkouts.path(), &[beyond_this_build.to_string()]);
    let source = PinnedSource::in_a_checkout(
        &AbsoluteDirectory::of(directory).expect("a temporary directory is absolute"),
    )
    .expect("a source inside a checkout");

    load_after_updating_if_it_must(
        self_replacement,
        &[source],
        Labels {
            class: MachineClass::Personal,
            host: Host::Workstation,
        },
        machine,
        &repositories_root(),
        Reporting::opening(RunKind::Apply).report(),
        operator,
    )
    .await
}

#[tokio::test]
async fn a_configuration_stating_a_generation_this_build_cannot_read_puts_the_question() {
    let alice = Answering::confirming();

    loading_a_configuration_beyond_this_build(
        &machine_behind_a_newer_configurator(),
        &alice,
        &SelfReplacement::Available,
    )
    .await
    .expect("the newer build is obtained");

    assert_eq!(alice.questions_put.get(), 1);
}

#[tokio::test]
async fn declining_the_newer_build_leaves_the_machine_as_it_was() {
    let machine = machine_behind_a_newer_configurator();
    let before = machine.fingerprint();

    let loaded = loading_a_configuration_beyond_this_build(
        &machine,
        &Answering::declining(),
        &SelfReplacement::Available,
    )
    .await;

    assert!(
        matches!(loaded, Ok(Loaded::DeclinedTheNewerBuild)),
        "{loaded:?}"
    );
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn an_answer_given_in_advance_obtains_the_newer_build_without_a_prompt() {
    let machine = machine_behind_a_newer_configurator();
    let in_advance = Answering::in_advance();

    let loaded = loading_a_configuration_beyond_this_build(
        &machine,
        &in_advance,
        &SelfReplacement::Available,
    )
    .await;

    assert!(
        matches!(loaded, Ok(Loaded::ObtainedANewerBuild(_))),
        "{loaded:?}"
    );
    let reports = machine.configurator_reports().unwrap_or_default();
    assert!(reports.contains(A_NEWER_CONFIGURATOR), "{reports}");
    assert_eq!(in_advance.questions_put.get(), 1);
}

#[tokio::test]
async fn a_run_that_already_replaced_an_earlier_build_asks_nothing_and_installs_nothing() {
    let machine = machine_behind_a_newer_configurator();
    let alice = Answering::confirming();

    let loaded = loading_a_configuration_beyond_this_build(
        &machine,
        &alice,
        &SelfReplacement::Spent {
            replaced: Version::try_from("3.18.0").expect("a version"),
        },
    )
    .await;

    let StillUnreadable { refusal, replaced } = loaded
        .expect_err("the newest build cannot read it either")
        .downcast()
        .expect("a configuration no build reads yet");
    assert_eq!(
        replaced,
        Version::try_from("3.18.0").expect("the build this one replaced")
    );
    assert!(refusal.is_answered_by_a_newer_build(), "{refusal:?}");
    assert_eq!(alice.questions_put.get(), 0);
    let reports = machine.configurator_reports().unwrap_or_default();
    assert!(
        reports.ends_with(CONFIGURATOR_VERSION_RUNNING_AND_NEWEST_PUBLISHED),
        "{reports}"
    );
}
