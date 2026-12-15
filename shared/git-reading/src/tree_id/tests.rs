use super::*;

const A_TREE: &str = "b1e0c6787928148c87dbdd0ce9855b5a60d8d532";

#[track_caller]
fn refused(spelled: &str) -> String {
    TreeId::try_from(spelled)
        .expect_err("the spelling is refused")
        .spelled()
        .to_owned()
}

#[test]
fn a_tree_id_spells_itself_back_exactly_as_it_was_read() {
    let tree = TreeId::try_from(A_TREE).expect("a full tree id");

    assert_eq!(tree.to_string(), A_TREE);
}

#[test]
fn an_abbreviated_tree_id_is_refused() {
    assert_eq!(refused(&A_TREE[..10]), &A_TREE[..10]);
}

#[test]
fn an_upper_case_tree_id_is_refused_so_one_tree_has_one_spelling() {
    let upper_case = A_TREE.to_uppercase();

    assert_eq!(refused(&upper_case), upper_case);
}

#[test]
fn a_tree_id_one_letter_of_which_is_not_hexadecimal_is_refused() {
    let one_letter_off = A_TREE.replacen('b', "z", 1);

    assert_eq!(refused(&one_letter_off), one_letter_off);
}

#[test]
fn a_sha_256_object_name_is_refused() {
    let longer = format!("{A_TREE}{}", &A_TREE[..24]);

    assert_eq!(refused(&longer), longer);
}

#[test]
fn a_tree_id_is_written_as_its_bare_text() {
    let tree = TreeId::try_from(A_TREE).expect("a full tree id");

    assert_eq!(
        serde_json::to_string(&tree).expect("a tree id serializes"),
        format!("\"{A_TREE}\"")
    );
}

#[test]
fn a_stored_tree_id_reads_back_as_the_one_written() {
    let read: TreeId =
        serde_json::from_str(&format!("\"{A_TREE}\"")).expect("a stored tree id reads back");

    assert_eq!(read, TreeId::try_from(A_TREE).expect("a full tree id"));
}

#[test]
fn a_stored_tree_id_shorter_than_a_full_one_is_refused_when_read() {
    let refused = serde_json::from_str::<TreeId>("\"b1e0c67879\"");

    assert_eq!(
        refused.expect_err("a short tree id is refused").to_string(),
        NotATreeId("b1e0c67879".to_owned()).to_string()
    );
}
