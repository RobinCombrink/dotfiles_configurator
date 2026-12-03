use child_answer::ask;
use child_answer::git_environment::unredirected;

const ROLE_VARIABLE: &str = "SEEDING_TEST_ROLE";
const FAILING: &str = "fail";
const FIXTURE: &str = "a_fixture_that_fails_only_in_its_role";
const SEED: &str = "8675309";

#[test]
fn a_fixture_that_fails_only_in_its_role() {
    let _seeding = seeding::seeding!();
    assert_ne!(
        std::env::var(ROLE_VARIABLE).as_deref(),
        Ok(FAILING),
        "the fixture fails in its role"
    );
}

#[test]
fn a_failing_test_shows_the_line_that_reruns_it_with_the_same_seed() {
    let output = ask(
        unredirected(std::env::current_exe().expect("this test binary's own path"))
            .env(ROLE_VARIABLE, FAILING)
            .env("TEST_SEED", SEED)
            .args(["--exact", FIXTURE]),
    )
    .expect("to run the fixture");
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(
        shown.contains(&format!(
            "TEST_SEED={SEED} cargo test -p child-answer {FIXTURE}\n"
        )),
        "the failing fixture showed:\n{shown}"
    );
}
