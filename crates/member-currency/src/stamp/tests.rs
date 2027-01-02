use {
    super::*,
    seeding::{Seeding, rand::RngExt},
};

fn a_commit_spelled_with_a_letter(seeding: &mut Seeding) -> String {
    let letter = char::from(seeding.random_range(b'a'..=b'f'));
    std::iter::once(letter)
        .chain((1..40).map(|_| {
            char::from_digit(seeding.random_range(0..16), 16).expect("a hexadecimal digit")
        }))
        .collect()
}

fn a_binary_name(seeding: &mut Seeding) -> BinaryName {
    let name = seeding::a_file_name(seeding);
    seeding.accepted(BinaryName::try_from(name.as_str()))
}

fn naming_no_commit(printed: &str) -> Stamp<String> {
    Stamp::Unreadable(UnreadableStamp::NamesNoCommit {
        printed: printed.to_owned(),
    })
}

fn reported_by(binary: &BinaryName, printed: &str) -> Stamp<String> {
    Stamp::reported_by(binary, Ok(printed))
}

#[test]
fn a_binary_naming_itself_and_a_commit_reports_that_commit() {
    let mut seeding = seeding::seeding!();
    let binary = a_binary_name(&mut seeding);
    let commit = a_commit_spelled_with_a_letter(&mut seeding);

    assert_eq!(
        reported_by(&binary, &format!("{binary} {commit}\n")),
        Stamp::Commit(seeding.accepted(Commit::try_from(commit.as_str())))
    );
}

#[test]
fn a_binary_built_under_no_repository_reports_an_unrecorded_build() {
    let binary = a_binary_name(&mut seeding::seeding!());

    assert_eq!(
        reported_by(&binary, &format!("{binary} unrecorded\n")),
        Stamp::Unrecorded
    );
}

#[test]
fn a_binary_built_before_the_stamp_reporting_its_package_version_is_unreadable() {
    let binary = a_binary_name(&mut seeding::seeding!());

    assert_eq!(
        reported_by(&binary, &format!("{binary} 0.1.0\n")),
        naming_no_commit(&format!("{binary} 0.1.0"))
    );
}

#[test]
fn a_binary_reporting_another_name_is_unreadable_even_beside_a_commit() {
    let mut seeding = seeding::seeding!();
    let binary = a_binary_name(&mut seeding);
    let commit = a_commit_spelled_with_a_letter(&mut seeding);
    let printed = format!("another-{binary} {commit}");

    assert_eq!(reported_by(&binary, &printed), naming_no_commit(&printed));
}

#[test]
fn a_commit_spelled_in_capitals_is_not_one_the_stamp_writes() {
    let mut seeding = seeding::seeding!();
    let binary = a_binary_name(&mut seeding);
    let commit = a_commit_spelled_with_a_letter(&mut seeding);
    let printed = format!("{binary} {}", commit.to_uppercase());

    assert_eq!(reported_by(&binary, &printed), naming_no_commit(&printed));
}

#[test]
fn an_abbreviated_commit_is_told_as_no_commit() {
    let mut seeding = seeding::seeding!();
    let binary = a_binary_name(&mut seeding);
    let commit = a_commit_spelled_with_a_letter(&mut seeding);
    let printed = format!("{binary} {}", &commit[..9]);

    assert_eq!(reported_by(&binary, &printed), naming_no_commit(&printed));
}

#[test]
fn a_binary_that_could_not_be_asked_holds_what_the_caller_was_told() {
    let binary = a_binary_name(&mut seeding::seeding!());
    let refused = "exited with 2".to_owned();

    assert_eq!(
        Stamp::reported_by(&binary, Err::<&str, _>(refused.clone())),
        Stamp::Unreadable(UnreadableStamp::RunFailed(refused))
    );
}
