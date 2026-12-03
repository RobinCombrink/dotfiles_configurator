use super::*;

#[test]
fn the_unrecorded_sentinel_is_refused_so_an_unstamped_build_never_reads_as_a_commit() {
    assert!(Commit::try_from(UNRECORDED).is_err());
}

#[test]
fn the_directive_names_the_variable_the_commit_macro_reads() {
    assert_eq!(
        commit_directive("a-stamp"),
        "cargo::rustc-env=BUILD_STAMP_COMMIT=a-stamp"
    );
}
