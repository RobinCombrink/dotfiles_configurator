use super::*;
use crate::seeders::{commit, git_answering, word};
use seeding::a_file_name;

fn directory(spelled: &str) -> MemberDirectory {
    MemberDirectory::root()
        .joined(spelled)
        .expect("a directory beneath the root")
}

#[test]
fn the_lock_and_the_workspace_manifest_are_stamped_from_whatever_the_closure_holds() {
    let mut seeding = seeding::seeding!();
    let member = a_file_name(&mut seeding);

    let stamped = stamped_paths(&MemberDirectory::root(), [&directory(&member)].into_iter());

    assert_eq!(
        stamped,
        BTreeSet::from(["Cargo.lock".to_owned(), "Cargo.toml".to_owned(), member])
    );
}

#[test]
fn every_directory_the_closure_reaches_is_stamped_from_beside_the_member_itself() {
    let mut seeding = seeding::seeding!();
    let reached = format!("tools/{}", a_file_name(&mut seeding));

    let stamped = stamped_paths(
        &MemberDirectory::root(),
        [&directory("member"), &directory(&reached)].into_iter(),
    );

    assert_eq!(
        stamped,
        BTreeSet::from([
            "Cargo.lock".to_owned(),
            "Cargo.toml".to_owned(),
            "member".to_owned(),
            reached
        ])
    );
}

#[test]
fn a_member_at_the_repository_root_is_stamped_from_the_whole_tree() {
    assert!(
        stamped_paths(
            &MemberDirectory::root(),
            [&MemberDirectory::root()].into_iter()
        )
        .contains(".")
    );
}

#[test]
fn a_workspace_rooted_below_the_top_level_is_stamped_beneath_its_root() {
    let mut seeding = seeding::seeding!();
    let below = a_file_name(&mut seeding);

    let stamped = stamped_paths(&directory(&below), [&directory("member")].into_iter());

    assert_eq!(
        stamped,
        BTreeSet::from([
            format!("{below}/Cargo.lock"),
            format!("{below}/Cargo.toml"),
            format!("{below}/member"),
        ])
    );
}

#[test]
fn the_workspace_is_rooted_where_gits_prefix_for_the_crate_stops_naming_its_member() {
    let mut seeding = seeding::seeding!();
    let below = a_file_name(&mut seeding);

    let rooted = workspace_prefix(&format!("{below}/tools/gate"), &directory("tools/gate"))
        .expect("the member ends the prefix");

    assert_eq!(rooted, directory(&below));
}

#[test]
fn a_workspace_whose_member_is_where_git_places_the_crate_is_rooted_at_the_top_level() {
    let rooted =
        workspace_prefix("tools/gate", &directory("tools/gate")).expect("the member is the prefix");

    assert_eq!(rooted, MemberDirectory::root());
}

#[test]
fn a_workspace_whose_member_the_prefix_does_not_end_in_is_rooted_above_the_checkout() {
    assert!(matches!(
        workspace_prefix("gate", &directory("tools/gate")),
        Err(Unstampable::RootedAboveTheCheckout { .. })
    ));
}

#[test]
fn a_member_ending_the_prefix_only_part_way_through_a_name_is_rooted_above_the_checkout() {
    assert!(matches!(
        workspace_prefix("subtools/gate", &directory("tools/gate")),
        Err(Unstampable::RootedAboveTheCheckout { .. })
    ));
}

#[test]
fn a_crate_below_the_top_level_is_placed_by_the_prefix_git_names() {
    let mut seeding = seeding::seeding!();
    let top_level = format!("/{}", a_file_name(&mut seeding));
    let prefix = format!(
        "{}/{}",
        a_file_name(&mut seeding),
        a_file_name(&mut seeding)
    );

    let checkout = placed_by(&format!("{top_level}\n{prefix}/\n")).expect("a placed checkout");

    assert_eq!(
        (checkout.top_level, checkout.member),
        (PathBuf::from(top_level), prefix)
    );
}

#[test]
fn a_crate_at_the_top_level_is_placed_at_the_root_directory() {
    let mut seeding = seeding::seeding!();
    let top_level = format!("/{}", a_file_name(&mut seeding));

    let checkout = placed_by(&format!("{top_level}\n\n")).expect("a placed checkout");

    assert_eq!(checkout.member, "");
}

#[test]
fn an_answer_naming_no_top_level_refuses_rather_than_reading_as_no_repository() {
    assert!(matches!(placed_by("\n"), Err(Unstampable::Unplaced(_))));
}

#[test]
fn a_build_on_a_commit_is_stamped_with_that_commit() {
    let mut seeding = seeding::seeding!();
    let commit = commit(&mut seeding);
    let spelled = commit.as_str().to_owned();

    assert_eq!(stamp_of(Some(commit)), spelled);
}

#[test]
fn a_build_on_no_commit_is_stamped_unrecorded() {
    assert_eq!(stamp_of(None), UNRECORDED);
}

#[test]
fn a_revision_that_is_not_a_commit_refuses_rather_than_reading_as_no_repository() {
    let mut seeding = seeding::seeding!();
    let branch = word(&mut seeding);

    let Err(Unstampable::NotACommit(refusal)) =
        commit_in(&git_answering(format!("{branch}\n").as_bytes()))
    else {
        panic!("a branch name read as a revision is not a commit");
    };

    assert_eq!(refusal.to_string(), format!("{branch:?} is not a commit"));
}

#[test]
fn a_refusal_over_a_revision_names_what_git_answered_with() {
    let mut seeding = seeding::seeding!();
    let branch = word(&mut seeding);

    let refusal = commit_in(&git_answering(format!("{branch}\n").as_bytes()))
        .expect_err("a branch name is not a commit");

    assert_eq!(
        refusal.to_string(),
        format!(
            "git answered `log -1 --format=%H` with a revision where {branch:?} is not a \
             commit, so the build cannot be stamped"
        )
    );
}

#[test]
fn a_revision_spelled_in_bytes_that_are_not_text_refuses_rather_than_being_repaired() {
    assert!(matches!(
        commit_in(&git_answering(b"\xff\xfe")),
        Err(Unstampable::NotText { .. })
    ));
}

#[test]
fn no_commit_touching_the_stamped_paths_is_no_commit_rather_than_refusing() {
    assert!(
        commit_in(&git_answering(b""))
            .expect("an empty answer is no refusal")
            .is_none()
    );
}
