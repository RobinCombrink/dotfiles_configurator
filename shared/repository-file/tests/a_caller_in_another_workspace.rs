use std::path::{Path, PathBuf};

use child_answer::ask;
use child_answer::git_environment::unredirected;
use tempfile::TempDir;

const CALLER_SOURCE: &str =
    "fn main() { print!(\"{}\", repository_file::repository_file!(\"Cargo.toml\").display()); }\n";

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().expect("a file beneath the root"))
        .expect("the file's directory");
    std::fs::write(path, contents).expect("the file is written");
}

fn a_workspace_whose_member_prints_its_repository_file(repository: &Path) {
    write(
        repository,
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"tools/caller\"]\n",
    );
    write(
        repository,
        "tools/caller/Cargo.toml",
        &format!(
            "[package]\nname = \"caller\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
             [dependencies]\nrepository-file = {{ path = '{}' }}\n",
            env!("CARGO_MANIFEST_DIR")
        ),
    );
    write(repository, "tools/caller/src/main.rs", CALLER_SOURCE);
}

fn canonical(path: impl Into<PathBuf>) -> PathBuf {
    let path = path.into();
    std::fs::canonicalize(&path)
        .unwrap_or_else(|fault| panic!("{} does not resolve: {fault}", path.display()))
}

#[test]
fn a_caller_in_another_workspace_reaches_the_repository_holding_it() {
    let repository = TempDir::new().expect("a scratch repository");
    a_workspace_whose_member_prints_its_repository_file(repository.path());

    let ran = ask(unredirected(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(repository.path().join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", repository.path().join("target")))
    .expect("cargo to run the caller");
    assert!(
        ran.status.success(),
        "the caller did not run: {}",
        String::from_utf8_lossy(&ran.stderr)
    );

    let printed = String::from_utf8(ran.stdout).expect("the caller prints a path as text");
    assert_eq!(
        canonical(printed),
        canonical(repository.path().join("Cargo.toml"))
    );
}
