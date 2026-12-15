//! Own test binary: names the user's git configuration through a process-wide environment
//! variable, so no other test may share its process.
use git_seeding::{DEFAULT_BRANCH, a_commit, a_committed_repository, git};
use tempfile::TempDir;

const CONFIGURATION: &str = "[tag]\n\tgpgSign = true\n\
                             [merge]\n\tff = only\n\
                             [gpg]\n\tprogram = no-such-program\n";

#[test]
fn a_seeded_merge_and_tag_are_made_whatever_the_users_configuration_says() {
    let mut seeding = seeding::seeding!();
    let home = TempDir::new().expect("a directory for the configuration");
    let configuration = home.path().join("gitconfig");
    std::fs::write(&configuration, CONFIGURATION).expect("the configuration is written");
    // SAFETY: this binary holds no other test, and nothing it started is running yet.
    unsafe { std::env::set_var("GIT_CONFIG_GLOBAL", &configuration) };
    let repository = a_committed_repository(&mut seeding);
    let at = repository.path();
    git(at, &["switch", "--quiet", "--create", "side"]);
    let aside = a_commit(&mut seeding).made_in(at);
    git(at, &["switch", "--quiet", DEFAULT_BRANCH]);
    let onward = a_commit(&mut seeding).made_in(at);

    git(at, &["merge", "--quiet", "--no-edit", "side"]);
    git(at, &["tag", "-a", "-m", "release", "v1"]);

    assert_eq!(
        git(at, &["rev-parse", "HEAD^1", "HEAD^2"]),
        format!("{onward}\n{aside}")
    );
    assert_eq!(git(at, &["cat-file", "-t", "v1"]), "tag");
}
