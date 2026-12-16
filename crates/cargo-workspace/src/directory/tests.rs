use proptest::prelude::*;

use super::MemberDirectory;

proptest! {
    #[test]
    fn a_relative_path_of_plain_parts_names_the_directory_it_spells(
        parts in proptest::collection::vec("[a-z][a-z0-9_-]{0,8}", 1..5),
    ) {
        let spelled = parts.join("/");

        prop_assert_eq!(
            MemberDirectory::root().joined(&spelled).map(|joined| joined.as_str().to_owned()),
            Some(spelled)
        );
    }

    #[test]
    fn climbing_more_parts_than_the_directory_holds_leaves_the_root(
        parts in proptest::collection::vec("[a-z]{1,8}", 0..4),
        extra in 1usize..4,
    ) {
        let directory = MemberDirectory::root().joined(&parts.join("/")).expect("inside the root");
        let climb = vec![".."; parts.len() + extra].join("/");

        prop_assert_eq!(directory.joined(&climb), None);
    }

    #[test]
    fn climbing_back_out_of_a_part_just_entered_names_the_same_directory(
        parts in proptest::collection::vec("[a-z]{1,8}", 0..4),
        entered in "[a-z]{1,8}",
    ) {
        let directory = MemberDirectory::root().joined(&parts.join("/")).expect("inside the root");

        prop_assert_eq!(directory.joined(&format!("{entered}/..")), Some(directory));
    }

    #[test]
    fn a_directory_contains_itself_and_every_path_beneath_it(
        parts in proptest::collection::vec("[a-z]{1,8}", 0..4),
        beneath in proptest::collection::vec("[a-z][a-z.]{0,8}", 0..4),
    ) {
        let directory = MemberDirectory::root().joined(&parts.join("/")).expect("inside the root");
        let path = directory.joined(&beneath.join("/")).expect("beneath the directory");

        prop_assert!(directory.contains(path.as_str()));
    }

    #[test]
    fn a_directory_does_not_contain_a_sibling_its_own_name_begins(
        parts in proptest::collection::vec("[a-z]{1,8}", 1..4),
        appended in "[a-z]{1,4}",
        beneath in proptest::collection::vec("[a-z]{1,8}", 0..3),
    ) {
        let directory = MemberDirectory::root().joined(&parts.join("/")).expect("inside the root");
        let sibling = format!("{}{appended}", directory.as_str());
        let path = std::iter::once(sibling).chain(beneath).collect::<Vec<_>>().join("/");

        prop_assert!(!directory.contains(&path));
    }

    #[test]
    fn a_directory_relative_to_an_ancestor_joins_back_onto_it(
        parts in proptest::collection::vec("[a-z]{1,8}", 0..4),
        beneath in proptest::collection::vec("[a-z]{1,8}", 0..4),
    ) {
        let ancestor = MemberDirectory::root().joined(&parts.join("/")).expect("inside the root");
        let directory = ancestor.joined(&beneath.join("/")).expect("beneath the ancestor");
        let relative = directory.relative_to(&ancestor).expect("beneath the ancestor");

        prop_assert_eq!(relative.as_str(), beneath.join("/"));
        prop_assert_eq!(ancestor.joined(relative.as_str()), Some(directory));
    }

    #[test]
    fn a_directory_is_not_relative_to_a_sibling_its_own_name_begins(
        parts in proptest::collection::vec("[a-z]{1,8}", 1..4),
        appended in "[a-z]{1,4}",
    ) {
        let directory = MemberDirectory::root().joined(&parts.join("/")).expect("inside the root");
        let sibling = MemberDirectory::root()
            .joined(&format!("{}{appended}", directory.as_str()))
            .expect("inside the root");

        prop_assert_eq!(sibling.relative_to(&directory), None);
    }
}

#[test]
fn an_absolute_path_is_no_member_directory() {
    assert_eq!(MemberDirectory::root().joined("/srv/gate"), None);
}

#[test]
fn a_path_naming_a_drive_is_no_member_directory() {
    assert_eq!(MemberDirectory::root().joined("C:\\gate"), None);
}

#[test]
fn a_path_written_with_backslashes_names_the_same_directory_as_one_with_slashes() {
    assert_eq!(
        MemberDirectory::root().joined("tools\\gate"),
        MemberDirectory::root().joined("tools/gate")
    );
}
