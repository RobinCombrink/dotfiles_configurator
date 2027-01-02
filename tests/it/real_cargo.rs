use {
    configuration::PackageName,
    dotfiles_configurator::convergence::cargo_listing::{
        BinaryFileName, InstalledCrate, InstalledFrom, installed_crates,
    },
    std::{
        collections::BTreeSet,
        fs,
        path::PathBuf,
        process::{Command, Output},
    },
    tempfile::TempDir,
};

const MANIFEST: &str = r#"[package]
name = "toolbox"
version = "0.1.0"
edition = "2024"

[workspace]
"#;

struct InstallRoot {
    directory: TempDir,
}

impl InstallRoot {
    fn beside_a_crate_of_two_binaries() -> Self {
        let directory = tempfile::tempdir().expect("a directory");
        let binaries = directory.path().join("toolbox/src/bin");
        fs::create_dir_all(&binaries).expect("a crate's folders");
        fs::write(directory.path().join("toolbox/Cargo.toml"), MANIFEST).expect("a manifest");
        for binary in ["hammer", "saw"] {
            fs::write(binaries.join(format!("{binary}.rs")), "fn main() {}\n").expect("a binary");
        }
        Self { directory }
    }

    fn holding_the_crate() -> Self {
        let root = Self::beside_a_crate_of_two_binaries();
        succeeded(&root.install(&[]));
        root
    }

    fn cargo(&self, arguments: &[&str]) -> Output {
        Command::new("cargo")
            .args(arguments)
            .arg("--root")
            .arg(self.directory.path().join("root"))
            .env("CARGO_TARGET_DIR", self.directory.path().join("target"))
            .env("CARGO_TERM_COLOR", "never")
            .output()
            .expect("cargo runs")
    }

    fn install(&self, extra: &[&str]) -> Output {
        let source = self.source().display().to_string();
        self.cargo(
            &[
                &["install", "--offline", "--debug", "--path", &source],
                extra,
            ]
            .concat(),
        )
    }

    fn source(&self) -> PathBuf {
        self.directory.path().join("toolbox")
    }

    fn binary(&self, name: &str) -> PathBuf {
        self.directory.path().join("root/bin").join(file_of(name))
    }

    fn listed(&self) -> Vec<InstalledCrate> {
        let listing = self.cargo(&["install", "--list"]);
        succeeded(&listing);
        installed_crates(&String::from_utf8_lossy(&listing.stdout)).expect("a listing that reads")
    }

    fn files_under_the_root(&self) -> BTreeSet<String> {
        fs::read_dir(self.directory.path().join("root"))
            .expect("the root")
            .map(|entry| {
                let name = entry.expect("an entry").file_name();
                name.to_string_lossy().into_owned()
            })
            .collect()
    }
}

fn file_of(binary: &str) -> String {
    format!("{binary}{}", std::env::consts::EXE_SUFFIX)
}

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cargo_lists_a_crate_from_a_folder_with_its_version_its_folder_and_its_binaries() {
    let root = InstallRoot::holding_the_crate();

    let listed = root.listed();

    let [installed] = <[InstalledCrate; 1]>::try_from(listed).expect("one crate");
    let InstalledFrom::Path(folder) = &installed.source else {
        panic!("{installed:?}");
    };
    assert_eq!(
        (
            installed.crate_name.clone(),
            installed.version.to_string(),
            dunce::canonicalize(folder).expect("the folder listed"),
            installed
                .binary_files
                .iter()
                .map(BinaryFileName::to_string)
                .collect::<Vec<_>>(),
        ),
        (
            PackageName::try_from("toolbox").expect("a package name"),
            "0.1.0".to_owned(),
            dunce::canonicalize(root.source()).expect("the crate's folder"),
            vec![file_of("hammer"), file_of("saw")],
        )
    );
}

#[test]
fn cargo_refuses_to_uninstall_a_crate_missing_a_binary_and_removes_nothing() {
    let root = InstallRoot::holding_the_crate();
    let recorded = root.listed();
    fs::remove_file(root.binary("saw")).expect("the binary goes");

    let refused = root.cargo(&["uninstall", "toolbox"]);

    assert_eq!(
        (
            refused.status.code(),
            root.listed(),
            root.binary("hammer").exists()
        ),
        (Some(101), recorded, true)
    );
}

#[test]
fn cargo_uninstalls_a_crate_whose_missing_binary_an_empty_file_stands_in_for() {
    let root = InstallRoot::holding_the_crate();
    fs::write(root.binary("saw"), []).expect("an empty file");

    succeeded(&root.cargo(&["uninstall", "toolbox"]));

    assert_eq!(root.listed(), Vec::new());
}

#[test]
fn an_untracked_install_leaves_only_binaries_in_its_root() {
    let root = InstallRoot::beside_a_crate_of_two_binaries();

    succeeded(&root.install(&["--no-track"]));

    assert_eq!(
        (
            root.files_under_the_root(),
            root.binary("hammer").exists(),
            root.binary("saw").exists()
        ),
        (BTreeSet::from(["bin".to_owned()]), true, true)
    );
}

#[test]
fn cargo_refuses_an_untracked_install_over_the_binaries_of_an_earlier_one() {
    let root = InstallRoot::beside_a_crate_of_two_binaries();
    succeeded(&root.install(&["--no-track"]));

    let refused = root.install(&["--no-track"]);

    assert_eq!(refused.status.code(), Some(101));
}
