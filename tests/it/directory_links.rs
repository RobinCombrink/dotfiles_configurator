// ADR 0063
use {
    crate::{
        declarations::{
            Reporting, declaring, dotfiles_repository, enacted, plan, planned,
            read_out_of_the_dotfiles_repository,
        },
        fake_machine::{FakeMachine, dotfiles_repository_path, home_directory_path},
    },
    configuration::{
        DirectoryLinks, Identity, LinkPath, LinkSource, Marker, Requirement, Resource, Symlink,
        WithinTheRepository,
    },
    dotfiles_configurator::{
        convergence::{ChangeSet, Impediment, marked_folders::MarkedFolders},
        desired_state::{ChangeSetResource, ConflictingClaims},
        machine::local::LocalMachine,
        reporting::RunKind,
    },
    std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    },
};

const MARKER: &str = ".claude-plugin/plugin.json";

fn mods() -> PathBuf {
    dotfiles_repository_path().join("claude").join("mods")
}

fn skills() -> PathBuf {
    home_directory_path().join(".claude").join("skills")
}

fn mods_linked_into_skills() -> Resource {
    Resource::DirectoryLinks(DirectoryLinks {
        source_directory: WithinTheRepository::try_from(PathBuf::from("claude/mods"))
            .expect("a directory within the repository"),
        link_directory: PathBuf::from(".claude/skills"),
        marker: Marker::try_from(PathBuf::from(MARKER)).expect("a marker"),
    })
}

fn link(source_path: &str, link_path: &str) -> Resource {
    Resource::Symlink(Symlink {
        source: LinkSource::DotfilesRepository(PathBuf::from(source_path)),
        link_path: PathBuf::from(link_path),
    })
}

fn hold_folder(machine: &FakeMachine, name: &str) {
    machine.holds_path(&mods());
    machine.holds_path(&mods().join(name));
}

fn hold_mod(machine: &FakeMachine, name: &str) {
    hold_folder(machine, name);
    machine.holds_path(&mods().join(name).join(".claude-plugin"));
    machine.holds_path(&mods().join(name).join(MARKER));
}

fn hold_link_to(machine: &FakeMachine, name: &str) {
    machine.add_link(skills().join(name), mods().join(name));
}

fn to_change(change_set: &ChangeSet) -> Vec<String> {
    change_set
        .changes
        .iter()
        .map(|change| change.resource.name())
        .map(|name| name.replace('\\', "/"))
        .collect()
}

#[tokio::test]
async fn each_folder_holding_the_marker_is_linked_under_its_own_name_and_nothing_else_is() {
    let machine = FakeMachine::default();
    hold_mod(&machine, "tracker");
    hold_folder(&machine, "tests");
    machine.holds_path(&mods().join("README.md"));

    enacted(
        &declaring(vec![mods_linked_into_skills()], Vec::new()),
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    assert_eq!(
        ["tracker", "tests", "README.md"].map(|name| machine.link_at(&skills().join(name))),
        [Some(mods().join("tracker")), None, None]
    );
}

#[tokio::test]
async fn links_made_from_a_written_out_list_are_right_as_they_stand() {
    let machine = FakeMachine::default();
    let names = ["pr-band", "tracker"];
    for name in names {
        hold_mod(&machine, name);
        hold_link_to(&machine, name);
    }

    let change_set = planned(
        &declaring(vec![mods_linked_into_skills()], Vec::new()),
        &machine,
    )
    .await;

    assert!(!change_set.would_enact_something(), "{change_set}");
    let converged: Vec<PathBuf> = change_set
        .converged
        .iter()
        .map(|resource| PathBuf::from(resource.name()))
        .collect();
    for name in names {
        assert!(
            converged.contains(&Path::new(".claude/skills").join(name)),
            "{converged:?}"
        );
    }
}

#[tokio::test]
async fn a_link_declared_both_ways_is_one_link() {
    let machine = FakeMachine::default();
    hold_mod(&machine, "tracker");

    let change_set = planned(
        &declaring(
            vec![
                link("claude/mods/tracker", ".claude/skills/tracker"),
                mods_linked_into_skills(),
            ],
            Vec::new(),
        ),
        &machine,
    )
    .await;

    assert_eq!(to_change(&change_set), [".claude/skills/tracker"]);
}

#[tokio::test]
async fn a_symlink_from_another_source_at_a_folders_link_path_is_refused() {
    let machine = FakeMachine::default();
    hold_mod(&machine, "tracker");

    let refusal = plan(
        &declaring(
            vec![
                link("elsewhere/tracker", ".claude/skills/tracker"),
                mods_linked_into_skills(),
            ],
            Vec::new(),
        ),
        &machine,
        Reporting::opening(RunKind::Plan).report(),
    )
    .await
    .expect_err("two sources for one link");

    let conflict: ConflictingClaims = refusal.downcast().expect("conflicting claims");
    assert_eq!(
        conflict.identity,
        Identity::Symlink(LinkPath::under_home(
            &home_directory_path(),
            Path::new(".claude/skills/tracker")
        ))
    );
}

#[tokio::test]
async fn folders_are_linked_in_the_apply_that_clones_the_repository_holding_them() {
    let machine = FakeMachine::default();
    for held in [
        "claude/mods",
        "claude/mods/tracker",
        "claude/mods/tracker/.claude-plugin",
        "claude/mods/tracker/.claude-plugin/plugin.json",
    ] {
        machine.repository_holds(PathBuf::from(held));
    }
    let desired_state = read_out_of_the_dotfiles_repository(
        vec![mods_linked_into_skills()],
        Vec::new(),
        Vec::new(),
    );

    let before_the_clone = planned(&desired_state, &machine).await;
    enacted(
        &desired_state,
        &machine,
        &Reporting::opening(RunKind::Apply),
    )
    .await;

    let [blocked] = &before_the_clone.blocked[..] else {
        panic!("expected the links alone to be blocked: {before_the_clone}");
    };
    let Impediment::Absent(absent) = &blocked.impediment else {
        panic!("expected the clone to be what is absent: {before_the_clone}");
    };
    assert_eq!(
        absent,
        &Requirement::ClonedRepository {
            repository: dotfiles_repository(),
            clone_directory: dotfiles_repository_path(),
        }
    );
    assert_eq!(
        machine.link_at(&skills().join("tracker")),
        Some(mods().join("tracker"))
    );
}

#[tokio::test]
async fn a_source_directory_that_cannot_be_listed_blocks_its_links_and_no_other_resource() {
    let machine = FakeMachine::default();
    hold_mod(&machine, "tracker");
    machine.holds_path(&dotfiles_repository_path().join("gitconfig"));
    machine.make_directory_unreadable(mods());

    let change_set = planned(
        &declaring(
            vec![mods_linked_into_skills(), link("gitconfig", ".gitconfig")],
            Vec::new(),
        ),
        &machine,
    )
    .await;

    let blocked: Vec<Resource> = change_set
        .blocked
        .iter()
        .filter_map(|blocked| match &blocked.resource {
            ChangeSetResource::Declared(resource) => Some(resource.declared().clone()),
            _ => None,
        })
        .collect();
    assert_eq!(blocked, [mods_linked_into_skills()], "{change_set}");
    assert_eq!(to_change(&change_set), [".gitconfig"]);
}

#[tokio::test]
async fn a_source_directory_the_repository_does_not_hold_blocks_its_links_and_keeps_those_made() {
    let machine = FakeMachine::default();
    hold_link_to(&machine, "tracker");

    let change_set = planned(
        &declaring(vec![mods_linked_into_skills()], Vec::new()),
        &machine,
    )
    .await;

    assert_eq!(change_set.blocked.len(), 1, "{change_set}");
    assert_eq!(change_set.withdrawals, []);
}

#[test]
fn only_a_folder_holding_the_marker_is_found_among_what_a_real_directory_holds() {
    let directory = tempfile::tempdir().expect("a directory");
    let source_directory = directory.path().join("mods");
    fs::create_dir_all(source_directory.join("tracker").join(".claude-plugin")).unwrap();
    fs::write(source_directory.join("tracker").join(MARKER), "{}").unwrap();
    fs::create_dir_all(source_directory.join("half").join(".claude-plugin")).unwrap();
    fs::create_dir_all(source_directory.join("tests")).unwrap();
    fs::write(source_directory.join("README.md"), "mods").unwrap();
    let reporting = Reporting::opening(RunKind::Plan);
    let machine = LocalMachine::new(
        reporting.report(),
        directory.path().to_path_buf(),
        directory.path().join("tools"),
    )
    .expect("a machine");

    let found = MarkedFolders {
        source_directory,
        marker: PathBuf::from(MARKER),
    }
    .names(&machine)
    .expect("a directory that can be listed");

    assert_eq!(found, BTreeSet::from([PathBuf::from("tracker")]));
}
