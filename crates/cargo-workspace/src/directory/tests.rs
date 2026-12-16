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

#[test]
fn a_directory_contains_a_path_beneath_it_and_not_one_merely_sharing_its_prefix() {
    let tools = MemberDirectory::root()
        .joined("tools/gate")
        .expect("inside the root");

    assert!(tools.contains("tools/gate/src/main.rs"));
    assert!(!tools.contains("tools/gateway/src/main.rs"));
}
