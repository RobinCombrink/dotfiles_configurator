//! Own test binary: sets process-wide git environment variables to prove a child
//! does not inherit them, so no other test may share its process.
use std::process::Command;

use child_answer::git_environment::{INJECTING_VARIABLES, REDIRECTING_VARIABLES, unredirected};

#[cfg(windows)]
fn listing_its_environment() -> Command {
    let mut listing = unredirected("cmd");
    listing.args(["/C", "set"]);
    listing
}

#[cfg(not(windows))]
fn listing_its_environment() -> Command {
    unredirected("env")
}

#[test]
fn a_child_started_unredirected_sees_none_of_the_variables_that_would_redirect_or_configure_git() {
    let inherited: Vec<&str> = REDIRECTING_VARIABLES
        .into_iter()
        .chain(INJECTING_VARIABLES)
        .collect();
    for variable in &inherited {
        // SAFETY: this binary holds no other test, and nothing it started is running yet.
        unsafe { std::env::set_var(variable, "/the/pushing/repository/.git") };
    }

    let listed =
        child_answer::ask(&mut listing_its_environment()).expect("the child lists its environment");

    assert!(listed.status.success(), "{listed:?}");
    let environment = String::from_utf8_lossy(&listed.stdout);
    let seen: Vec<&str> = inherited
        .into_iter()
        .filter(|variable| {
            environment
                .lines()
                .any(|line| line.starts_with(&format!("{variable}=")))
        })
        .collect();
    assert_eq!(seen, Vec::<&str>::new(), "the child saw: {environment}");
}
