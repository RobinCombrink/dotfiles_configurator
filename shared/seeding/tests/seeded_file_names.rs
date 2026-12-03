use seeding::a_file_name;

const DRAWS: usize = 1000;

fn drawn_file_names() -> Vec<String> {
    let mut seeding = seeding::seeding!();
    (0..DRAWS).map(|_| a_file_name(&mut seeding)).collect()
}

#[test]
fn a_file_name_draws_five_to_twelve_letters_because_every_digitless_reserved_device_name_is_three_long()
 {
    let outside: Vec<String> = drawn_file_names()
        .into_iter()
        .filter(|name| {
            !(5..=12).contains(&name.len()) || !name.bytes().all(|byte| byte.is_ascii_lowercase())
        })
        .collect();

    assert_eq!(outside, Vec::<String>::new());
}

#[test]
fn a_file_name_can_be_as_short_as_five_letters() {
    let shortest = drawn_file_names().into_iter().map(|name| name.len()).min();

    assert_eq!(shortest, Some(5));
}

#[test]
fn a_file_name_can_be_as_long_as_twelve_letters() {
    let longest = drawn_file_names().into_iter().map(|name| name.len()).max();

    assert_eq!(longest, Some(12));
}
