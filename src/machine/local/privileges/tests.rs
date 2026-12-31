use {super::*, anyhow::anyhow};

#[test]
fn an_apply_that_is_not_elevated_says_so() {
    let [elevation, _] = opening_lines(false, &Ok(true));

    assert_eq!(elevation, "this apply is not elevated");
}

#[test]
fn an_elevated_apply_says_so() {
    let [elevation, _] = opening_lines(true, &Ok(true));

    assert_eq!(elevation, "this apply is elevated");
}

#[test]
fn developer_mode_that_is_off_is_recorded_as_off() {
    let [_, developer_mode] = opening_lines(false, &Ok(false));

    assert_eq!(developer_mode, "Developer Mode is off");
}

#[test]
fn developer_mode_that_is_on_is_recorded_as_on() {
    let [_, developer_mode] = opening_lines(false, &Ok(true));

    assert_eq!(developer_mode, "Developer Mode is on");
}

#[test]
fn developer_mode_that_could_not_be_read_is_recorded_with_why_rather_than_as_off() {
    let [_, developer_mode] = opening_lines(false, &Err(anyhow!("Access is denied.")));

    assert!(
        developer_mode.contains("Access is denied."),
        "{developer_mode}"
    );
}
