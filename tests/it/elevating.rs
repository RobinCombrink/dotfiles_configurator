use {
    crate::{
        declarations::{
            Reporting, declared_application, enacted, linked_under_home,
            read_out_of_the_dotfiles_repository, symlink_from_the_dotfiles_repository,
        },
        fake_machine::{FakeMachine, PRIVILEGE_NOT_HELD, dotfiles_repository_path},
    },
    configuration::{ApplicationName, Resource},
    dotfiles_configurator::{
        convergence::{
            ApplyOutcome, HeldReason, Lane,
            apply::{Failure, FailureReason},
        },
        ending::Convergence,
        machine::ElevatedWork,
        reporting::{Entry, EntryStatus, RunKind},
    },
    std::path::PathBuf,
};

const GITCONFIG_SOURCE: &str = "gitconfig/.gitconfig";
const GITCONFIG_LINK: &str = ".gitconfig";
const NPMRC_SOURCE: &str = "npm/.npmrc";
const NPMRC_LINK: &str = ".npmrc";

fn gitconfig() -> Resource {
    symlink_from_the_dotfiles_repository(GITCONFIG_SOURCE, GITCONFIG_LINK)
}

fn machine_refusing_links_to(sources: &[&str]) -> FakeMachine {
    let machine = FakeMachine::default();
    for source in sources {
        machine.repository_holds(PathBuf::from(source));
    }
    machine.refuse_links_for_want_of_a_privilege();
    machine
}

fn steam_demands_elevation_on(machine: &FakeMachine) {
    machine.make_installer_demand_elevation(&ApplicationName::from("Steam"));
}

fn is_installed(machine: &FakeMachine, name: &str) -> bool {
    machine.application_is_installed(&ApplicationName::from(name))
}

async fn applied(
    machine: &FakeMachine,
    resources: Vec<Resource>,
    reporting: &Reporting,
) -> ApplyOutcome {
    enacted(
        &read_out_of_the_dotfiles_repository(resources, Vec::new(), Vec::new()),
        machine,
        reporting,
    )
    .await
}

async fn applying(machine: &FakeMachine, resources: Vec<Resource>) -> ApplyOutcome {
    applied(machine, resources, &Reporting::opening(RunKind::Apply)).await
}

fn failed_names(outcome: &ApplyOutcome) -> Vec<String> {
    outcome
        .work
        .failed
        .iter()
        .map(|failure| failure.resource.name())
        .collect()
}

#[tokio::test]
async fn a_link_refused_for_want_of_a_privilege_is_made_once_alice_allows_elevation() {
    let machine = machine_refusing_links_to(&[GITCONFIG_SOURCE]);
    machine.allow_elevation();

    let outcome = applying(&machine, vec![gitconfig()]).await;

    assert_eq!(
        linked_under_home(&machine, GITCONFIG_LINK),
        Some(dotfiles_repository_path().join(GITCONFIG_SOURCE))
    );
    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
}

#[tokio::test]
async fn an_installer_that_demands_elevation_is_run_once_alice_allows_elevation() {
    let machine = FakeMachine::default();
    steam_demands_elevation_on(&machine);
    machine.allow_elevation();

    let outcome = applying(&machine, vec![declared_application("Steam")]).await;

    assert!(is_installed(&machine, "Steam"));
    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
}

#[tokio::test]
async fn everything_a_pass_is_refused_without_elevation_is_elevated_under_one_prompt() {
    let machine = machine_refusing_links_to(&[GITCONFIG_SOURCE, NPMRC_SOURCE]);
    machine.clone_dotfiles_repository();
    steam_demands_elevation_on(&machine);
    machine.allow_elevation();

    let outcome = applying(
        &machine,
        vec![
            gitconfig(),
            symlink_from_the_dotfiles_repository(NPMRC_SOURCE, NPMRC_LINK),
            declared_application("Steam"),
        ],
    )
    .await;

    assert_eq!(outcome.convergence(), Convergence::Converged, "{outcome:?}");
    assert_eq!(machine.elevation_prompts(), 1);
}

#[tokio::test]
async fn an_entry_waiting_on_elevation_is_reported_once_when_the_elevated_run_settles_it() {
    let machine = FakeMachine::default();
    steam_demands_elevation_on(&machine);
    machine.allow_elevation();
    let reporting = Reporting::opening(RunKind::Apply);

    applied(&machine, vec![declared_application("Steam")], &reporting).await;

    let installing_steam = Entry::new(Lane::Install, &declared_application("Steam"));
    let (_, steam) = reporting
        .states_by_entry()
        .into_iter()
        .find(|(entry, _)| *entry == installing_steam)
        .expect("Steam's states");
    assert!(
        matches!(
            steam[..],
            [EntryStatus::Running { .. }, EntryStatus::Converged { .. }]
        ),
        "{steam:?}"
    );
}

#[tokio::test]
async fn declining_elevation_holds_everything_that_needed_it() {
    let machine = machine_refusing_links_to(&[GITCONFIG_SOURCE]);
    steam_demands_elevation_on(&machine);
    machine.decline_elevation();

    let outcome = applying(&machine, vec![gitconfig(), declared_application("Steam")]).await;

    let mut held: Vec<(String, HeldReason)> = outcome
        .work
        .held
        .iter()
        .map(|held| (held.resource.name(), held.reason.clone()))
        .collect();
    held.sort_by(|(one, _), (other, _)| one.cmp(other));
    assert_eq!(
        held,
        [
            (GITCONFIG_LINK.to_owned(), HeldReason::ElevationDeclined),
            ("Steam".to_owned(), HeldReason::ElevationDeclined),
        ]
    );
    assert_eq!(failed_names(&outcome), Vec::<String>::new());
}

#[tokio::test]
async fn declined_elevation_is_asked_for_once_rather_than_on_every_pass() {
    let machine = FakeMachine::default();
    steam_demands_elevation_on(&machine);
    machine.decline_elevation();

    applying(
        &machine,
        vec![
            declared_application("Steam"),
            declared_application("Neovim"),
        ],
    )
    .await;

    assert!(is_installed(&machine, "Neovim"));
    assert_eq!(machine.elevation_prompts(), 1);
}

#[tokio::test]
async fn an_entry_the_elevated_run_fails_is_reported_failed_without_failing_the_rest() {
    let machine = machine_refusing_links_to(&[GITCONFIG_SOURCE]);
    steam_demands_elevation_on(&machine);
    machine.make_installing_fail(&ApplicationName::from("Steam"));
    machine.allow_elevation();

    let outcome = applying(&machine, vec![gitconfig(), declared_application("Steam")]).await;

    assert_eq!(failed_names(&outcome), ["Steam"]);
    assert_eq!(
        linked_under_home(&machine, GITCONFIG_LINK),
        Some(dotfiles_repository_path().join(GITCONFIG_SOURCE))
    );
}

#[tokio::test]
async fn an_apply_already_elevated_reports_a_refused_link_as_failed_rather_than_asking_again() {
    let machine = machine_refusing_links_to(&[GITCONFIG_SOURCE]);
    machine.start_the_apply_elevated();

    let outcome = applying(&machine, vec![gitconfig()]).await;

    let [
        Failure {
            resource,
            reason: FailureReason::Refused(refusal),
        },
    ] = outcome.work.failed.as_slice()
    else {
        panic!("{outcome:?}");
    };
    assert_eq!(resource.name(), GITCONFIG_LINK);
    assert!(
        matches!(refusal.work(), ElevatedWork::Link { .. }),
        "{refusal:?}"
    );
    assert_eq!(refusal.os_error(), PRIVILEGE_NOT_HELD);
    assert_eq!(machine.elevation_prompts(), 0);
}
