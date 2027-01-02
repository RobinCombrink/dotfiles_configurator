use {
    super::*,
    crate::ending::{ApplyEnding, Convergence, Successor},
    configuration::{Host, Labels, MachineClass},
    std::{fs, path::Path},
    tempfile::TempDir,
};

struct EndingAs(ApplyEnding);

impl Subcommand for EndingAs {
    const KIND: RunKind = RunKind::Apply;
    type Ending = ApplyEnding;

    async fn run(self, _: &Surroundings, _: &RunReport) -> Result<ApplyEnding> {
        Ok(self.0)
    }
}

struct FailingWith(&'static str);

impl Subcommand for FailingWith {
    const KIND: RunKind = RunKind::Plan;
    type Ending = Convergence;

    async fn run(self, _: &Surroundings, _: &RunReport) -> Result<Convergence> {
        Err(anyhow!(self.0))
    }
}

fn surroundings_in(directory: &Path) -> Surroundings {
    Surroundings {
        home_directory: directory.to_path_buf(),
        tool_directory: directory.join("tool"),
        repositories_root: RepositoriesRoot::try_from(directory.join("Repositories"))
            .expect("an absolute repositories root"),
    }
}

fn logs_of(surroundings: &Surroundings) -> Vec<(String, String)> {
    fs::read_dir(surroundings.tool_directory.join("logs"))
        .expect("a log directory")
        .map(|entry| entry.expect("a readable entry"))
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                fs::read_to_string(entry.path()).expect("a log written as text"),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_run_exits_with_the_status_of_its_own_ending() {
    let directory = TempDir::new().unwrap();
    let ending = ApplyEnding::HandedOver(Successor { status: -7 });

    let status = status_of(EndingAs(ending), &surroundings_in(directory.path())).await;

    assert_eq!(status, -7);
}

#[tokio::test]
async fn a_run_that_failed_exits_one() {
    let directory = TempDir::new().unwrap();

    let status = status_of(
        FailingWith("no such source"),
        &surroundings_in(directory.path()),
    )
    .await;

    assert_eq!(status, 1);
}

#[tokio::test]
async fn a_failure_is_written_to_the_log_of_the_run_that_failed() {
    let directory = TempDir::new().unwrap();
    let surroundings = surroundings_in(directory.path());

    status_of(FailingWith("no such source"), &surroundings).await;

    let logs = logs_of(&surroundings);
    let [(name, log)] = logs.as_slice() else {
        panic!("one run opens one log: {logs:?}");
    };
    assert!(name.starts_with("plan"), "{name}");
    assert!(log.contains("no such source"), "{log}");
}

#[tokio::test]
async fn a_run_writes_the_labels_it_resolved_to_its_log() {
    let directory = TempDir::new().unwrap();
    let surroundings = surroundings_in(directory.path());
    let named = Labels {
        class: MachineClass::Work,
        host: Host::Cloud,
    };

    status_of(
        Plan(RunArguments {
            labels: Some(named),
            sources: Vec::new(),
        }),
        &surroundings,
    )
    .await;

    let logs = logs_of(&surroundings);
    let [(_, log)] = logs.as_slice() else {
        panic!("one run opens one log: {logs:?}");
    };
    assert!(
        log.lines().any(|line| {
            line.contains(&named.class.to_string()) && line.contains(&named.host.to_string())
        }),
        "{log}"
    );
}

#[tokio::test]
async fn a_run_whose_log_cannot_be_opened_exits_one() {
    let directory = TempDir::new().unwrap();
    let surroundings = surroundings_in(directory.path());
    fs::write(
        &surroundings.tool_directory,
        "a file where a folder belongs",
    )
    .unwrap();

    let status = status_of(EndingAs(ApplyEnding::DidNothing), &surroundings).await;

    assert_eq!(status, 1);
}
