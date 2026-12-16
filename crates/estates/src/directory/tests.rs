use std::path::{Path, PathBuf};

use platform::Platform;

use super::*;
use crate::seeders::rooted;

#[test]
fn a_relative_directory_is_refused() {
    let refusal =
        Directory::try_from(PathBuf::from("clone").join("src")).expect_err("a relative directory");

    let DirectoryRefused::Relative(path) = refusal else {
        panic!("a relative directory was refused as {refusal}");
    };
    assert_eq!(path, PathBuf::from("clone").join("src"));
}

#[test]
fn a_parent_step_is_folded_into_the_component_before_it() {
    let mut seeding = seeding::seeding!();
    let root = rooted(&mut seeding);

    let asked = Directory::try_from(root.join("work").join("..").join("personal"))
        .expect("an absolute directory");

    assert_eq!(asked.as_path(), root.join("personal"));
}

#[test]
fn a_current_step_is_dropped() {
    let mut seeding = seeding::seeding!();
    let root = rooted(&mut seeding);

    let asked =
        Directory::try_from(root.join(".").join("personal")).expect("an absolute directory");

    assert_eq!(asked.as_path(), root.join("personal"));
}

#[test]
fn a_directory_is_at_its_own_root() {
    let mut seeding = seeding::seeding!();
    let root = rooted(&mut seeding);

    let asked = Directory::try_from(root.clone()).expect("an absolute directory");

    assert!(asked.is_at_or_beneath(&root, Platform::Elsewhere));
}

#[test]
fn a_directory_holding_the_root_is_not_beneath_it() {
    let mut seeding = seeding::seeding!();
    let root = rooted(&mut seeding);
    let above = root
        .parent()
        .expect("a rooted path with a parent")
        .to_path_buf();

    let asked = Directory::try_from(above).expect("an absolute directory");

    assert!(!asked.is_at_or_beneath(&root, Platform::Elsewhere));
}

#[test]
fn on_windows_components_compare_whatever_their_case() {
    assert!(at_or_beneath(
        Path::new("/Repositories/Work/clone"),
        Path::new("/repositories/work"),
        Platform::Windows
    ));
}

#[test]
fn elsewhere_components_compare_exactly() {
    assert!(!at_or_beneath(
        Path::new("/Repositories/Work/clone"),
        Path::new("/repositories/work"),
        Platform::Elsewhere
    ));
}

#[cfg(windows)]
#[test]
fn a_verbatim_prefix_is_stripped() {
    let asked = Directory::try_from(PathBuf::from(r"\\?\C:\Repositories\work"))
        .expect("an absolute directory");

    assert_eq!(asked.as_path(), Path::new(r"C:\Repositories\work"));
}

#[cfg(windows)]
#[test]
fn a_unc_directory_is_kept_as_written() {
    let asked =
        Directory::try_from(PathBuf::from(r"\\server\share\work")).expect("an absolute directory");

    assert_eq!(asked.as_path(), Path::new(r"\\server\share\work"));
}
