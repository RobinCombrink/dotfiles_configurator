use {
    crate::{
        declarations::{Reporting, declaring},
        fake_machine::FakeMachine,
    },
    dotfiles_configurator::{
        apply_lock::ApplyLock,
        configuration::{Package, PackageCurrency, Resource, WingetPackage},
        confirmation::Operator,
        convergence::{Enactment, apply::apply},
        currency::SelfReplacement,
        prerequisite::SigningIn,
        reporting::RunKind,
    },
    std::path::Path,
};

async fn applying_to(machine: &FakeMachine, tool_directory: &Path) -> Result<usize, String> {
    let alone = ApplyLock::taken(tool_directory).map_err(|untaken| untaken.to_string())?;
    let powershell = Resource::Package(Package::Winget(WingetPackage {
        id: "Microsoft.PowerShell".into(),
        version: PackageCurrency::Latest,
    }));
    let enactment = apply(
        &alone,
        &declaring(vec![powershell], Vec::new()),
        machine,
        Reporting::opening(RunKind::Apply).report(),
        &Operator::AnsweredInAdvance,
        &SigningIn::none(),
        &SelfReplacement::Available,
    )
    .await
    .expect("an apply that runs");

    match enactment {
        Enactment::Enacted(outcome) => Ok(outcome.work.converged.len()),
        Enactment::Declined | Enactment::ReplacedItself { .. } => panic!("{enactment:?}"),
    }
}

#[tokio::test]
async fn an_apply_begun_while_another_runs_is_refused_and_changes_nothing() {
    let tool_directory = tempfile::tempdir().expect("a tool directory");
    let (first, second) = (FakeMachine::default(), FakeMachine::default());
    let untouched = second.fingerprint();

    let applied = tokio::join!(
        applying_to(&first, tool_directory.path()),
        applying_to(&second, tool_directory.path()),
    );

    assert_eq!(applied, (Ok(1), Err("another apply is running".to_owned())));
    assert_eq!(second.fingerprint(), untouched);
}

#[tokio::test]
async fn an_apply_begun_once_another_has_ended_runs() {
    let tool_directory = tempfile::tempdir().expect("a tool directory");

    let applied = [
        applying_to(&FakeMachine::default(), tool_directory.path()).await,
        applying_to(&FakeMachine::default(), tool_directory.path()).await,
    ];

    assert_eq!(applied, [Ok(1), Ok(1)]);
}
