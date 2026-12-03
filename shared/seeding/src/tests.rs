use std::env::VarError;

use rand::RngExt;

use super::{RunSeed, Seed, Seeding, fnv_1a, libtest_test_name, run_rerun_line, test_rerun_line};

fn draws_from(seed: u64) -> Vec<u64> {
    drawn(Seeding::from_seed(Seed(seed)))
}

fn drawn(mut seeding: Seeding) -> Vec<u64> {
    (0..16).map(|_| seeding.random()).collect()
}

#[test]
fn the_scenario_hash_is_fnv_1a_as_published() {
    assert_eq!(fnv_1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv_1a(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn a_scenario_seed_is_the_hash_of_the_run_seed_and_the_scenario_name() {
    assert_eq!(
        Seed(42).for_scenario("Alice files an issue"),
        Seed(14342070928619678474)
    );
}

#[test]
fn two_scenarios_of_one_run_draw_differently() {
    let run = RunSeed(Seed(42));
    assert_ne!(
        drawn(run.for_scenario("Alice files an issue")),
        drawn(run.for_scenario("Bob closes an issue"))
    );
}

#[test]
fn the_run_rerun_line_names_the_seed_the_package_and_the_target() {
    assert_eq!(
        run_rerun_line(Seed(7), "tracker", "filing_issues"),
        "TEST_SEED=7 cargo test -p tracker --test filing_issues"
    );
}

#[test]
fn the_same_seed_gives_the_same_draws() {
    assert_eq!(draws_from(42), draws_from(42));
}

#[test]
fn different_seeds_give_different_draws() {
    assert_ne!(draws_from(42), draws_from(43));
}

#[derive(Debug)]
struct TitleTooLong;

#[test]
fn a_constructed_candidate_is_accepted_as_the_value() {
    let seeding = Seeding::from_seed(Seed(42));
    assert_eq!(
        seeding.accepted(Ok::<_, TitleTooLong>("Alice's issue")),
        "Alice's issue"
    );
}

#[test]
fn a_present_candidate_is_accepted_as_the_value() {
    let seeding = Seeding::from_seed(Seed(42));
    assert_eq!(seeding.accepted(Some("Alice's issue")), "Alice's issue");
}

#[test]
#[should_panic(expected = "seed 42 drew a value its constructor refused: TitleTooLong")]
fn a_refused_candidate_panics_naming_the_seed_and_the_error() {
    let seeding = Seeding::from_seed(Seed(42));
    seeding.accepted(Err::<&str, _>(TitleTooLong));
}

#[test]
#[should_panic(expected = "seed 42 drew a value its constructor refused")]
fn an_absent_candidate_panics_naming_the_seed() {
    let seeding = Seeding::from_seed(Seed(42));
    seeding.accepted(None::<&str>);
}

#[test]
fn a_written_seed_is_the_seed_drawn_from() {
    assert_eq!(Seed::from_variable(Ok("8675309".to_owned())), Seed(8675309));
}

#[test]
#[should_panic(expected = "TEST_SEED is `forty-two`, which is not a u64 seed")]
fn a_seed_that_is_not_a_u64_fails_naming_what_was_written() {
    Seed::from_variable(Ok("forty-two".to_owned()));
}

#[test]
#[should_panic(expected = "which is not a u64 seed")]
fn a_seed_that_is_not_unicode_fails() {
    Seed::from_variable(Err(VarError::NotUnicode("\u{fffd}".into())));
}

#[test]
fn the_rerun_line_names_the_seed_the_package_and_the_test() {
    assert_eq!(
        test_rerun_line(Seed(7), "tracker", Some("tests::alice_files_an_issue")),
        "TEST_SEED=7 cargo test -p tracker tests::alice_files_an_issue"
    );
}

#[test]
fn the_rerun_line_without_a_test_name_reruns_the_package() {
    assert_eq!(
        test_rerun_line(Seed(7), "tracker", None),
        "TEST_SEED=7 cargo test -p tracker"
    );
}

#[test]
fn a_test_thread_name_is_the_test_filter() {
    assert_eq!(
        libtest_test_name(Some("tests::alice_files_an_issue")),
        Some("tests::alice_files_an_issue")
    );
}

#[test]
fn a_thread_named_main_names_no_test() {
    assert_eq!(libtest_test_name(Some("main")), None);
}

#[test]
fn a_seeding_shows_the_seed_it_draws_from() {
    assert_eq!(
        format!("{:?}", Seeding::from_seed(Seed(42))),
        "Seeding { seed: 42, .. }"
    );
}

#[test]
fn a_thread_with_no_name_names_no_test() {
    assert_eq!(libtest_test_name(None), None);
}
