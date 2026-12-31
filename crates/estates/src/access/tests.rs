use super::*;

#[test]
fn an_access_is_about_the_owner_named_and_is_unowned_where_none_is() {
    let owner = Owner::try_from("acme").expect("an owner");

    assert_eq!(
        [Some(owner.clone()), None].map(Subject::from),
        [Subject::Owner(owner), Subject::Unowned]
    );
}
