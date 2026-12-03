use super::*;
use crate::seeders::{distinct_directories, extensions, files, program};
use seeding::a_file_name;

fn search_path(directories: &[&std::path::Path]) -> OsString {
    std::env::join_paths(directories).expect("directories joinable into a search path")
}

#[test]
fn a_program_is_found_through_the_first_extension_it_carries() {
    let mut seeding = seeding::seeding!();
    let [directory] =
        <[PathBuf; 1]>::try_from(distinct_directories(&mut seeding, 1)).expect("a directory");
    let name = a_file_name(&mut seeding);
    let [absent, first, later] =
        <[OsString; 3]>::try_from(extensions(&mut seeding, 3)).expect("three extensions");
    let carried = program(&directory, &name, &first);

    let found = find_program(
        &name,
        &search_path(&[&directory]),
        &[absent, first, later.clone()],
        &files(vec![
            directory.join(&name),
            program(&directory, &name, &later),
            carried.clone(),
        ]),
    );

    assert_eq!(found, Some(carried));
}

#[test]
fn the_earliest_directory_holding_the_program_wins() {
    let mut seeding = seeding::seeding!();
    let [empty, first, second] =
        <[PathBuf; 3]>::try_from(distinct_directories(&mut seeding, 3)).expect("three directories");
    let name = a_file_name(&mut seeding);
    let extensions = extensions(&mut seeding, 1);
    let earliest = program(&first, &name, &extensions[0]);

    let found = find_program(
        &name,
        &search_path(&[&empty, &first, &second]),
        &extensions,
        &files(vec![
            program(&second, &name, &extensions[0]),
            earliest.clone(),
        ]),
    );

    assert_eq!(found, Some(earliest));
}

#[test]
fn a_program_on_no_directory_of_the_search_path_is_not_found() {
    let mut seeding = seeding::seeding!();
    let [directory, elsewhere] =
        <[PathBuf; 2]>::try_from(distinct_directories(&mut seeding, 2)).expect("two directories");
    let name = a_file_name(&mut seeding);
    let extensions = extensions(&mut seeding, 1);

    let found = find_program(
        &name,
        &search_path(&[&directory]),
        &extensions,
        &files(vec![program(&elsewhere, &name, &extensions[0])]),
    );

    assert_eq!(found, None);
}

#[test]
fn a_command_shim_on_windows_resolves_to_the_full_path_of_the_shim() {
    let mut seeding = seeding::seeding!();
    let [directory] =
        <[PathBuf; 1]>::try_from(distinct_directories(&mut seeding, 1)).expect("a directory");
    let name = a_file_name(&mut seeding);
    let shim = program(&directory, &name, &OsString::from(".CMD"));

    let resolved = resolved_through(
        &name,
        &search_path(&[&directory]),
        Some(OsString::from(".EXE;.CMD")),
        Platform::Windows,
        &files(vec![directory.join(&name), shim.clone()]),
    );

    assert_eq!(resolved, Some(shim));
}

#[test]
fn a_plain_executable_elsewhere_resolves_to_its_full_path() {
    let mut seeding = seeding::seeding!();
    let [directory] =
        <[PathBuf; 1]>::try_from(distinct_directories(&mut seeding, 1)).expect("a directory");
    let name = a_file_name(&mut seeding);
    let executable = directory.join(&name);

    let resolved = resolved_through(
        &name,
        &search_path(&[&directory]),
        Some(OsString::from(".EXE;.CMD")),
        Platform::Elsewhere,
        &files(vec![
            program(&directory, &name, &OsString::from(".CMD")),
            executable.clone(),
        ]),
    );

    assert_eq!(resolved, Some(executable));
}

#[test]
fn a_program_on_windows_carries_one_of_the_extensions_the_environment_lists() {
    assert_eq!(
        executable_extensions(Some(OsString::from(".EXE;;.CMD")), Platform::Windows),
        [OsString::from(".EXE"), OsString::from(".CMD")]
    );
}

#[test]
fn a_program_on_windows_with_no_listed_extensions_carries_a_default_one() {
    assert_eq!(
        executable_extensions(None, Platform::Windows),
        [".COM", ".EXE", ".BAT", ".CMD"].map(OsString::from)
    );
}

#[test]
fn a_program_elsewhere_carries_no_extension_whatever_the_environment_lists() {
    assert_eq!(
        executable_extensions(Some(OsString::from(".EXE;.CMD")), Platform::Elsewhere),
        [OsString::new()]
    );
}
