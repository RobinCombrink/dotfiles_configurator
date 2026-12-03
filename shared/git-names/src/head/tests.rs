use super::*;

#[test]
fn a_ref_beneath_the_local_branches_is_the_branch_it_names() {
    let reference = RefName::try_from("refs/heads/ledger").expect("a ref");

    assert_eq!(
        Head::from(reference),
        Head::Branch(BranchName::try_from("ledger").expect("a branch name"))
    );
}

#[test]
fn a_ref_outside_the_local_branches_is_no_branch() {
    let reference = RefName::try_from("refs/remotes/origin/ledger").expect("a ref");

    assert_eq!(Head::from(reference.clone()), Head::OtherRef(reference));
}
