use proptest::prelude::*;
use proptest::sample::select;

use super::*;

const A_TREE: &str = "b1e0c6787928148c87dbdd0ce9855b5a60d8d532";
const FULL: &str = "[0-9a-f]{40}";

#[track_caller]
fn assert_refused_however_it_is_read(spelled: &str) {
    let refused = TreeId::try_from(spelled).expect_err("the spelling is refused");
    assert_eq!(refused.spelled(), spelled);

    let stored = serde_json::to_string(spelled).expect("text serializes");
    let refused = serde_json::from_str::<TreeId>(&stored).expect_err("the stored one is refused");
    assert!(
        refused.to_string().contains(&format!("{spelled:?}")),
        "{refused}"
    );
}

fn with_one_replaced(tree: &str, at: usize, by: char) -> String {
    tree.chars()
        .enumerate()
        .map(|(position, held)| if position == at { by } else { held })
        .collect()
}

proptest! {
    #[test]
    fn a_full_tree_id_is_shown_stored_and_read_back_as_it_was_spelled(spelled in FULL) {
        let tree = TreeId::try_from(spelled.as_str()).expect("a full tree id");
        let stored = format!("\"{spelled}\"");

        prop_assert_eq!(tree.to_string(), spelled);
        prop_assert_eq!(serde_json::to_string(&tree).expect("a tree id serializes"), stored.clone());
        prop_assert_eq!(serde_json::from_str::<TreeId>(&stored).expect("it reads back"), tree);
    }

    #[test]
    fn a_tree_id_of_any_other_length_is_refused(
        spelled in "[0-9a-f]{0,80}".prop_filter("not a full tree id", |spelled| spelled.len() != 40),
    ) {
        assert_refused_however_it_is_read(&spelled);
    }

    #[test]
    fn a_tree_id_with_one_upper_case_letter_is_refused_so_one_tree_has_one_spelling(
        tree in FULL,
        at in 0..40_usize,
        letter in select(vec!['A', 'B', 'C', 'D', 'E', 'F']),
    ) {
        assert_refused_however_it_is_read(&with_one_replaced(&tree, at, letter));
    }

    #[test]
    fn a_tree_id_one_letter_of_which_is_not_hexadecimal_is_refused(
        tree in FULL,
        at in 0..40_usize,
        letter in any::<char>().prop_filter("not hexadecimal", |letter| !letter.is_ascii_hexdigit()),
    ) {
        assert_refused_however_it_is_read(&with_one_replaced(&tree, at, letter));
    }
}

#[test]
fn a_tree_id_one_digit_short_one_long_or_of_sha_256_is_refused() {
    let twice = A_TREE.repeat(2);

    for length in [39, 41, 64] {
        assert_refused_however_it_is_read(&twice[..length]);
    }
}

#[test]
fn a_refused_tree_id_is_named_in_the_message() {
    let refused = TreeId::try_from("b1e0c67879").expect_err("a short tree id is refused");

    assert_eq!(refused.to_string(), "\"b1e0c67879\" is not a tree id");
}
