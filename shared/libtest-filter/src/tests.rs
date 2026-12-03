use super::Filter;

#[test]
fn a_test_name_handed_first_is_a_filter() {
    assert_eq!(
        Filter::read(["a_listing_answer_leaves_out_the_cursor_where_the_listing_is_whole"]),
        Filter::Named
    );
}

#[test]
fn a_filter_followed_by_options_is_still_a_filter() {
    assert_eq!(
        Filter::read(["action::tests", "--nocapture"]),
        Filter::Named
    );
}

#[test]
fn no_arguments_is_no_filter() {
    assert_eq!(Filter::read(Vec::<String>::new()), Filter::Absent);
}

#[test]
fn a_cucumber_option_handed_first_is_no_filter() {
    assert_eq!(Filter::read(["--fail-fast"]), Filter::Absent);
}

#[test]
fn the_value_of_a_cucumber_option_is_no_filter() {
    assert_eq!(
        Filter::read(["--name", "listing open items"]),
        Filter::Absent
    );
}

#[test]
fn a_short_cucumber_option_handed_first_is_no_filter() {
    assert_eq!(Filter::read(["-t", "@wip"]), Filter::Absent);
}
