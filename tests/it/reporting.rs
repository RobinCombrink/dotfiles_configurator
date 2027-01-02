use {
    crate::{
        declarations::{
            RIPGREP, Reporting, declared_application, declaring, enacted, neovim, publish_release,
            released_binary,
        },
        fake_machine::FakeMachine,
    },
    configuration::Resource,
    dotfiles_configurator::{
        convergence::ApplyOutcome, ending::Convergence, machine::ReadMachine, reporting::RunKind,
    },
};

async fn applied(
    machine: &FakeMachine,
    resources: Vec<Resource>,
    reporting: &Reporting,
) -> ApplyOutcome {
    enacted(&declaring(resources, Vec::new()), machine, reporting).await
}

fn last_shown(reporting: &Reporting) -> String {
    reporting
        .shown()
        .lines()
        .last()
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn a_run_writes_down_what_it_converged() {
    let reporting = Reporting::opening(RunKind::Apply);

    applied(
        &FakeMachine::default(),
        vec![declared_application("Neovim")],
        &reporting,
    )
    .await;

    let logged = reporting.logged();
    assert!(logged.contains("converged application Neovim"), "{logged}");
}

#[tokio::test]
async fn a_run_that_finds_no_drift_is_still_written_down() {
    let machine = FakeMachine::default();
    machine.install_application(&neovim());
    let reporting = Reporting::opening(RunKind::Apply);

    let outcome = applied(&machine, vec![declared_application("Neovim")], &reporting).await;

    assert!(outcome.work.converged.is_empty(), "{outcome:?}");
    assert_eq!(outcome.convergence(), Convergence::Converged);
    let logged = reporting.logged();
    assert!(logged.contains("reading application Neovim"), "{logged}");
}

#[tokio::test]
async fn a_run_closes_on_a_tally_of_what_it_converged_failed_and_held() {
    let machine = FakeMachine::default();
    machine.publish_a_newer_configurator("10.0.0");
    machine.own_binary_is_executing_and_will_not_release();
    let reporting = Reporting::opening(RunKind::Apply);

    let outcome = applied(&machine, Vec::new(), &reporting).await;

    assert_eq!(
        (
            outcome.work.converged.len(),
            outcome.work.failed.len(),
            outcome.work.held.len(),
        ),
        (0, 0, 1)
    );
    let closing = last_shown(&reporting);
    assert!(
        closing.starts_with("0 converged, 0 failed, 1 held, "),
        "{closing}"
    );
}

#[tokio::test]
async fn a_runs_tally_counts_what_is_still_blocked() {
    let machine = FakeMachine::default();
    publish_release(&machine, RIPGREP, "v15.1.0");
    machine.hold_binary(
        machine.binaries_directory().join("rg.exe"),
        "ripgrep version 15.1.0".to_owned(),
    );
    let reporting = Reporting::opening(RunKind::Apply);

    let outcome = applied(
        &machine,
        vec![released_binary("rg.exe", RIPGREP)],
        &reporting,
    )
    .await;

    assert_eq!(outcome.left.blocked.len(), 1);
    let closing = last_shown(&reporting);
    assert!(closing.contains(" 1 still blocked, "), "{closing}");
}
