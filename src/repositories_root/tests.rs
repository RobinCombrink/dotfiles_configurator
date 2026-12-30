use super::*;

#[test]
fn clones_go_under_the_root_of_the_c_drive_on_windows() {
    assert_eq!(
        repositories_root(Platform::Windows, Path::new("/home/alice")).to_str(),
        Some("C:\\Repositories")
    );
}

#[test]
fn clones_go_under_the_home_directory_everywhere_else() {
    assert_eq!(
        repositories_root(Platform::Elsewhere, Path::new("/home/alice")),
        Path::new("/home/alice").join("Repositories")
    );
}
