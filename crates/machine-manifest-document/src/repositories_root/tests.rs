use std::path::{MAIN_SEPARATOR_STR, PathBuf};

use super::*;

#[test]
fn an_estates_root_is_the_folder_named_for_it_directly_under_the_repositories_root() {
    let root = PathBuf::from(MAIN_SEPARATOR_STR).join("repositories");
    let repositories_root = RepositoriesRoot::try_from(root.clone()).expect("a rooted directory");
    let estate = EstateName::try_from("work").expect("an estate name");

    assert_eq!(repositories_root.estate_root(&estate), root.join("work"));
}
