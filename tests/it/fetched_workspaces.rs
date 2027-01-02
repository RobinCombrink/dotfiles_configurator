use {
    crate::{
        declarations::{
            LAST_KNOWN, ON_THE_REMOTE, Reporting, commit, content_named, declaring,
            dotfiles_repository, enacted, named_repository, package, plan, workspace_at,
        },
        fake_machine::{FakeMachine, dotfiles_repository_path},
    },
    clock::{Clock, Deadline, SystemClock},
    configuration::CargoWorkspace,
    dotfiles_configurator::{
        confirmation::{Confirm, Confirmation},
        convergence::{
            Enactment,
            apply::{StayedChanged, apply},
            clones_fetched::ClonesFetched,
        },
        currency::SelfReplacement,
        desired_state::DesiredState,
        ending::Convergence,
        machine::clone_fetching::{FETCHES_SHARE, FetchFailureCause, FetchLimit},
        prerequisite::SigningIn,
        reporting::{Remark, RunKind},
    },
    estates::{Account, TokenRefused},
    std::{num::NonZeroUsize, path::PathBuf, sync::Arc},
};

const NO_LOGIN: &str = "no oauth token found";
const INSTALLED_FROM: &str = "1111111111111111111111111111111111111111";

fn machine_with_both_tools_installed(last_known: &[(&str, &str)]) -> FakeMachine {
    let machine = FakeMachine::default();
    machine.clone_dotfiles_repository();
    machine.hold_cargo_workspace(
        dotfiles_repository_path(),
        workspace_at(LAST_KNOWN, last_known),
    );
    for (name, _) in last_known {
        machine.hold_cargo_binary(name, format!("{name} {INSTALLED_FROM}\n"));
        machine.hold_cargo_workspace_member_at(
            dotfiles_repository_path(),
            commit(INSTALLED_FROM),
            package(name),
            content_named("installed"),
        );
    }
    machine
}

fn of_the_dotfiles_workspace() -> DesiredState {
    declaring(
        Vec::new(),
        vec![CargoWorkspace::from(dotfiles_repository())],
    )
}

fn alice() -> Account {
    Account::try_from("alice").expect("an account")
}

#[test]
fn the_limit_is_half_the_processors_and_at_least_two() {
    let limits: Vec<usize> = [1, 2, 4, 7, 16]
        .into_iter()
        .map(|processors| {
            FetchLimit::for_processors(NonZeroUsize::new(processors).expect("some processors"))
                .at_once()
        })
        .collect();

    assert_eq!(limits, [2, 2, 2, 3, 8]);
}

#[tokio::test]
async fn more_clones_than_the_limit_wait_their_turn() {
    let machine = FakeMachine::default();
    let desired_state = declaring(
        Vec::new(),
        (0..7)
            .map(|nth| CargoWorkspace::from(named_repository(&format!("Alice/tools-{nth}"))))
            .collect(),
    );
    for workspace in &desired_state.workspaces {
        machine.holds_path(&workspace.clone_directory());
        machine.holds_path(&workspace.clone_directory().join(".git"));
        machine.hold_cargo_workspace(workspace.clone_directory(), workspace_at(LAST_KNOWN, &[]));
    }

    let clones = ClonesFetched::from_their_remotes(
        &desired_state.workspaces,
        &machine,
        Reporting::opening(RunKind::Apply).report(),
        FetchLimit::for_processors(NonZeroUsize::new(7).expect("some processors")),
        Deadline::after(SystemClock.instant(), FETCHES_SHARE),
    )
    .await;

    assert!(clones.fetched_any());
    assert!(clones.unfetched().is_empty());
    assert_eq!(machine.fetches().len(), 7);
    assert_eq!(machine.most_fetches_running(), 3);
}

#[tokio::test]
async fn an_apply_judges_a_member_against_the_tip_it_fetched() {
    let machine = machine_with_both_tools_installed(&[("stop-gate", "installed")]);
    machine.hold_remote_tip(
        dotfiles_repository_path(),
        workspace_at(ON_THE_REMOTE, &[("stop-gate", "changed on the remote")]),
    );

    let outcome = enacted(
        &of_the_dotfiles_workspace(),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let converged: Vec<String> = outcome
        .work
        .converged
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        converged
            .iter()
            .any(|resource| resource.contains("stop-gate")),
        "{converged:?}"
    );
    assert_eq!(machine.fetches().len(), 1);
}

#[tokio::test]
async fn a_plan_judges_against_the_last_known_tip_and_fetches_nothing() {
    let machine = machine_with_both_tools_installed(&[("stop-gate", "installed")]);
    machine.hold_remote_tip(
        dotfiles_repository_path(),
        workspace_at(ON_THE_REMOTE, &[("stop-gate", "changed on the remote")]),
    );
    let before = machine.fingerprint();

    let (change_set, _) = plan(
        &of_the_dotfiles_workspace(),
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect("a plan");

    assert!(change_set.is_converged(), "{change_set}");
    assert!(machine.fetches().is_empty());
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn a_workspace_not_cloned_yet_is_named_uncloned_and_not_unfetched() {
    let machine = machine_with_both_tools_installed(&[("stop-gate", "installed")]);
    let desired_state = declaring(
        Vec::new(),
        vec![
            CargoWorkspace::from(named_repository("Alice/uncloned")),
            CargoWorkspace::from(dotfiles_repository()),
        ],
    );
    let reporting = Reporting::opening(RunKind::Apply);

    enacted(&desired_state, &machine, &reporting).await;

    let fetched: Vec<PathBuf> = machine
        .fetches()
        .into_iter()
        .map(|(clone, _)| clone)
        .collect();
    assert_eq!(fetched, [dotfiles_repository_path()]);
    assert_eq!(
        reporting.remarks(),
        [Remark::Uncloned(desired_state.workspaces[0].to_string())]
    );
    let standing = reporting
        .tally()
        .left_standing
        .expect("a run that was not handed over");
    assert_eq!((standing.uncloned, standing.unfetched), (1, 0));
}

#[tokio::test]
async fn a_failed_fetch_is_listed_and_the_run_goes_on() {
    let machine =
        machine_with_both_tools_installed(&[("stop-gate", "changed"), ("reach", "installed")]);
    machine.hold_remote_tip(
        dotfiles_repository_path(),
        workspace_at(
            ON_THE_REMOTE,
            &[("stop-gate", "changed"), ("reach", "changed on the remote")],
        ),
    );
    machine.fail_the_fetch_of(dotfiles_repository_path(), FetchFailureCause::Deadline);
    let desired_state = of_the_dotfiles_workspace();
    let reporting = Reporting::opening(RunKind::Apply);

    let outcome = enacted(&desired_state, &machine, &reporting).await;

    for listed in [&reporting.proposed().unfetched, &outcome.left.unfetched] {
        let [unfetched] = &listed[..] else {
            panic!("expected one unfetched workspace, got {listed:?}");
        };
        assert_eq!(unfetched.workspace, desired_state.workspaces[0]);
        assert!(
            matches!(unfetched.failure.cause, FetchFailureCause::Deadline),
            "{unfetched:?}"
        );
    }
    assert_eq!(
        reporting.remarks(),
        [Remark::Unfetched(outcome.left.unfetched[0].to_string())]
    );
    let converged: Vec<String> = outcome
        .work
        .converged
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        converged.iter().any(|name| name.contains("stop-gate")),
        "{converged:?}"
    );
    assert!(
        !converged.iter().any(|name| name.contains("reach")),
        "{converged:?}"
    );
    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
}

fn account_signed_out(cause: &FetchFailureCause) -> Option<&Account> {
    match cause {
        FetchFailureCause::UnreadToken { account, .. } => Some(account),
        FetchFailureCause::RefusedCredential { account } => account.as_ref(),
        FetchFailureCause::Deadline
        | FetchFailureCause::OtherAddress
        | FetchFailureCause::Moved
        | FetchFailureCause::Gix(_) => None,
    }
}

#[tokio::test]
async fn a_clone_whose_account_is_signed_out_is_unfetched_naming_the_sign_in() {
    let causes = [
        FetchFailureCause::UnreadToken {
            account: alice(),
            refused: Arc::new(TokenRefused::NoLogin {
                account: alice(),
                complaint: NO_LOGIN.to_owned(),
            }),
        },
        FetchFailureCause::RefusedCredential {
            account: Some(alice()),
        },
    ];
    for cause in causes {
        let machine = machine_with_both_tools_installed(&[("stop-gate", "installed")]);
        machine.fail_the_fetch_of(dotfiles_repository_path(), cause);
        let reporting = Reporting::opening(RunKind::Apply);

        let outcome = enacted(&of_the_dotfiles_workspace(), &machine, &reporting).await;

        let [unfetched] = &outcome.left.unfetched[..] else {
            panic!("expected one unfetched workspace, got {outcome:?}");
        };
        assert_eq!(
            account_signed_out(&unfetched.failure.cause),
            Some(&alice()),
            "{unfetched:?}"
        );
        assert_eq!(
            reporting.remarks(),
            [Remark::Unfetched(unfetched.to_string())]
        );
        assert_eq!(machine.fetches().len(), 1);
        assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    }
}

struct Declining;

impl Confirm for Declining {
    fn confirmation(&self, _question: &str) -> Confirmation {
        Confirmation::Declined
    }
}

async fn declined_on(machine: &FakeMachine) -> StayedChanged {
    let reporting = Reporting::opening(RunKind::Apply);
    let enactment = apply(
        reporting.alone(),
        &of_the_dotfiles_workspace(),
        machine,
        reporting.report(),
        &Declining,
        &SigningIn::none(),
        &SelfReplacement::Available,
    )
    .await
    .expect("an apply that runs");

    match enactment {
        Enactment::Declined(stayed) => stayed,
        Enactment::Enacted(_) | Enactment::ReplacedItself { .. } => panic!("{enactment:?}"),
    }
}

#[tokio::test]
async fn a_declined_apply_says_what_it_fetched_and_enacts_nothing() {
    let machine = machine_with_both_tools_installed(&[("stop-gate", "changed")]);
    let before = machine.fingerprint();

    let stayed = declined_on(&machine).await;

    assert_eq!(
        stayed,
        StayedChanged {
            signed_in: Vec::new(),
            fetched_any_clone: true,
        }
    );
    assert_eq!(machine.fetches().len(), 1);
    assert_eq!(machine.fingerprint(), before);
}

#[tokio::test]
async fn a_declined_apply_whose_every_fetch_failed_says_nothing_was_changed() {
    let machine = machine_with_both_tools_installed(&[("stop-gate", "changed")]);
    machine.fail_the_fetch_of(dotfiles_repository_path(), FetchFailureCause::Deadline);

    let stayed = declined_on(&machine).await;

    assert_eq!(
        stayed,
        StayedChanged {
            signed_in: Vec::new(),
            fetched_any_clone: false,
        }
    );
}
