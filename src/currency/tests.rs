use {
    super::*,
    std::{collections::BTreeMap, path::Path},
};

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
fn a_released_binary_installs_at_its_name_within_the_binaries_directory() {
    let installed = own_currency().path_within(Path::new("binaries"));

    assert_eq!(installed.parent(), Some(Path::new("binaries")));
    assert_eq!(
        installed.file_stem(),
        Some(std::ffi::OsStr::new("dotfiles_configurator"))
    );
}

#[test]
fn the_version_a_released_build_reports_is_read_out_of_the_word_it_prints_it_in() {
    let printed = format!("{} 3.7.0", env!("CARGO_PKG_NAME"));

    assert_eq!(
        own_currency().reported_version(&printed).unwrap(),
        configuration::Version::try_from("3.7.0").unwrap()
    );
}

#[derive(serde::Deserialize)]
struct Workflow {
    jobs: BTreeMap<String, Job>,
}

#[derive(serde::Deserialize)]
struct Job {
    #[serde(default)]
    env: BTreeMap<String, String>,
}

fn assets_the_release_workflow_publishes() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/ci.yml");
    let written = std::fs::read_to_string(path).expect("the release workflow is readable");
    let workflow: Workflow = serde_saphyr::from_str(&written).expect("the release workflow parses");
    workflow
        .jobs
        .into_values()
        .filter_map(|mut job| job.env.remove("RELEASE_ASSET"))
        .collect()
}

#[test]
fn the_release_workflow_publishes_the_file_this_build_updates_itself_from() {
    assert_eq!(
        assets_the_release_workflow_publishes()
            .into_iter()
            .map(AssetPattern::Exact)
            .collect::<Vec<_>>(),
        [own_currency().asset]
    );
}
