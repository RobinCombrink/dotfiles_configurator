//! Own test binary: it sets the git environment a hook runs under with `std::env::set_var`,
//! which is process-wide and unsound beside other threads, so no other test may share its process.
use child_answer::git_environment::REDIRECTING_VARIABLES;
use git_names::Revision;
use git_reading::Repository;
use git_seeding::{a_commit, a_committed_repository, a_repository, head_of};
use tempfile::TempDir;

const INJECTED: [(&str, &str); 3] = [
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "extensions.refStorage"),
    ("GIT_CONFIG_VALUE_0", "reftable"),
];

const CONFIGURATION_FILES: [&str; 2] = ["GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"];

#[test]
fn the_repository_asked_about_is_read_whatever_variables_and_configuration_surround_it() {
    let mut seeding = seeding::seeding!();
    let pushing = a_committed_repository(&mut seeding);
    let asked = a_repository(&mut seeding);
    let committed = a_commit(&mut seeding)
        .holding("ledger.txt", "asked\n")
        .made_in(asked.path());
    assert_ne!(committed, head_of(pushing.path()));
    let home = TempDir::new().expect("a directory for the configuration");
    let configuration = home.path().join("gitconfig");
    std::fs::write(&configuration, "[extensions]\n\trefStorage = reftable\n")
        .expect("the configuration is written");
    let redirected = REDIRECTING_VARIABLES
        .map(|variable| (variable, pushing.path().join(".git").into_os_string()));
    let configured =
        CONFIGURATION_FILES.map(|variable| (variable, configuration.clone().into_os_string()));
    let injected = INJECTED.map(|(variable, value)| (variable, value.into()));
    for (variable, value) in redirected.into_iter().chain(configured).chain(injected) {
        // SAFETY: this binary holds no other test, and nothing it started is running yet.
        unsafe { std::env::set_var(variable, value) };
    }

    let repository = Repository::open(asked.path()).expect("the asked repository opens");
    let head = repository
        .resolve(&Revision::Head)
        .expect("the store reads")
        .expect("HEAD's commit");
    let ledger = repository
        .tree(&head)
        .expect("the store reads")
        .expect("HEAD's tree")
        .blob("ledger.txt")
        .expect("the store reads");

    assert_eq!(head, committed);
    assert_eq!(ledger, Some(b"asked\n".to_vec()));
}
