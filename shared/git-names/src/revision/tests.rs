use super::*;

const A_COMMIT: &str = "b1e0c6787928148c87dbdd0ce9855b5a60d8d532";

#[test]
fn a_commit_is_spelled_as_its_full_object_name() {
    let commit = Commit::try_from(A_COMMIT).expect("a full commit");

    assert_eq!(Revision::from(commit).to_string(), A_COMMIT);
}

#[test]
fn a_ref_is_spelled_as_written() {
    let reference = RefName::try_from("refs/remotes/origin/main").expect("a ref");

    assert_eq!(
        Revision::from(reference).to_string(),
        "refs/remotes/origin/main"
    );
}

#[test]
fn the_checked_out_commit_is_spelled_head() {
    assert_eq!(Revision::Head.to_string(), "HEAD");
}

#[test]
fn an_ancestor_is_spelled_as_the_generations_back_from_its_descendant() {
    let grandparent = Revision::Ancestor {
        of: Box::new(Revision::from(
            BranchName::try_from("ledger").expect("a branch name"),
        )),
        generations: NonZeroU32::new(2).expect("two is not zero"),
    };

    assert_eq!(grandparent.to_string(), "refs/heads/ledger~2");
}
