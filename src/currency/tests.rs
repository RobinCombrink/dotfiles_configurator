use super::*;

#[test]
fn the_release_this_build_updates_itself_from_is_named_by_the_crate_rather_than_by_hand() {
    assert_eq!(
        own_release_repository().repository,
        RepositoryName::from("dotfiles_configurator")
    );
}

#[test]
fn the_binary_this_build_installs_over_itself_carries_the_name_it_runs_under() {
    assert_eq!(
        own_currency().installed_name().file_name(),
        "dotfiles_configurator.exe"
    );
}

#[test]
fn the_version_a_released_build_reports_is_read_out_of_the_word_it_prints_it_in() {
    let printed = format!("{} 3.7.0", env!("CARGO_PKG_NAME"));

    assert_eq!(
        own_currency().reported_version(&printed).unwrap(),
        crate::version::Version::try_from("3.7.0").unwrap()
    );
}
