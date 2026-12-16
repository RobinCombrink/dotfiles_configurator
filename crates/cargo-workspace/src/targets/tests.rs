use std::collections::BTreeSet;

use crate::seeders::Fixture;
use crate::{LoadRefusal, TargetKind, TargetSource};

fn gate(edition: &str, rest: &str) -> String {
    format!("[package]\nname = \"gate\"\nversion = \"0.1.0\"\nedition = \"{edition}\"\n{rest}")
}

fn targets(fixture: &Fixture) -> BTreeSet<(String, Vec<String>, TargetSource)> {
    fixture
        .workspace()
        .members()
        .flat_map(|member| member.targets().to_vec())
        .map(|target| {
            (
                target.name().to_owned(),
                target.kind().kinds(),
                target.source().clone(),
            )
        })
        .collect()
}

fn binaries(fixture: &Fixture) -> BTreeSet<(String, TargetSource)> {
    fixture
        .workspace()
        .members()
        .flat_map(|member| member.targets().to_vec())
        .filter(|target| matches!(target.kind(), TargetKind::Binary(_)))
        .map(|target| (target.name().to_owned(), target.source().clone()))
        .collect()
}

fn beneath(path: &str) -> TargetSource {
    TargetSource::Beneath(path.to_owned())
}

fn refused_as_unparsable(fixture: &Fixture) -> bool {
    matches!(
        fixture.loaded(),
        Err(LoadRefusal::ManifestUnparsable { manifest, .. }) if manifest == "Cargo.toml"
    )
}

#[test]
fn a_2015_package_declaring_a_binary_discovers_no_other() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate(
                "2015",
                "\n[[bin]]\nname = \"census\"\npath = \"src/bin/census.rs\"\n",
            ),
        )
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/census.rs", "fn main() {}")
        .holding("src/bin/sweep.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([("census".to_owned(), beneath("src/bin/census.rs"))])
    );
}

#[test]
fn a_2015_package_declaring_a_binary_and_asking_for_discovery_discovers_the_rest() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate(
                "2015",
                "autobins = true\n\n[[bin]]\nname = \"census\"\npath = \"src/bin/census.rs\"\n",
            ),
        )
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/census.rs", "fn main() {}")
        .holding("src/bin/sweep.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(binaries(&fixture).len(), 3);
}

#[test]
fn a_2015_package_declaring_a_test_discovers_no_other() {
    let fixture = Fixture::new()
        .holding("Cargo.toml", &gate("2015", "\n[[test]]\nname = \"one\"\n"))
        .holding("src/lib.rs", "")
        .holding("tests/one.rs", "")
        .holding("tests/two.rs", "");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_discovered_binary_gives_way_to_a_declared_one_of_its_name() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate(
                "2021",
                "\n[[bin]]\nname = \"gate\"\npath = \"src/cli.rs\"\n",
            ),
        )
        .holding("src/main.rs", "fn main() {}")
        .holding("src/cli.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([("gate".to_owned(), beneath("src/cli.rs"))])
    );
}

#[test]
fn a_discovered_binary_gives_way_to_a_declared_one_at_its_path() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate(
                "2021",
                "\n[[bin]]\nname = \"other\"\npath = \"src/main.rs\"\n",
            ),
        )
        .holding("src/main.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([("other".to_owned(), beneath("src/main.rs"))])
    );
}

#[test]
fn a_declared_target_with_no_path_is_given_the_path_cargo_infers_with_discovery_off() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate(
                "2021",
                "autobins = false\nautotests = false\n\n[[bin]]\nname = \"gate\"\n\n\
                 [[bin]]\nname = \"b2\"\n\n[[test]]\nname = \"checks\"\n",
            ),
        )
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/b2.rs", "fn main() {}")
        .holding("src/bin/b3/main.rs", "fn main() {}")
        .holding("tests/checks.rs", "")
        .holding("tests/other.rs", "");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([
            ("gate".to_owned(), beneath("src/main.rs")),
            ("b2".to_owned(), beneath("src/bin/b2.rs")),
        ])
    );
}

#[test]
fn a_declared_binary_whose_file_cannot_be_inferred_is_refused() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate("2021", "\n[[bin]]\nname = \"nowhere\"\n"),
        )
        .holding("src/main.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_2015_binary_with_no_path_falls_back_on_a_source_file_of_its_name() {
    let fixture = Fixture::new()
        .holding("Cargo.toml", &gate("2015", "\n[[bin]]\nname = \"tool\"\n"))
        .holding("src/tool.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([("tool".to_owned(), beneath("src/tool.rs"))])
    );
}

#[test]
fn a_2015_binary_beside_a_library_takes_no_source_file_of_its_name() {
    let fixture = Fixture::new()
        .holding("Cargo.toml", &gate("2015", "\n[[bin]]\nname = \"tool\"\n"))
        .holding("src/lib.rs", "")
        .holding("src/tool.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_declared_library_with_no_file_to_infer_is_refused() {
    let fixture = Fixture::new()
        .holding("Cargo.toml", &gate("2021", "\n[lib]\nname = \"core\"\n"))
        .holding("src/main.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn two_binaries_of_one_name_are_refused() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate(
                "2021",
                "\n[[bin]]\nname = \"x\"\npath = \"src/bin/a.rs\"\n\n\
                 [[bin]]\nname = \"x\"\npath = \"src/bin/b.rs\"\n",
            ),
        )
        .holding("src/bin/a.rs", "fn main() {}")
        .holding("src/bin/b.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn every_kind_of_target_is_discovered_where_cargo_looks() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[package]\nname = \"gate-keeper\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [lib]\ncrate-type = [\"rlib\", \"cdylib\"]\n",
        )
        .holding("src/lib.rs", "")
        .holding("src/main.rs", "fn main() {}")
        .holding("build.rs", "fn main() {}")
        .holding("examples/walk/main.rs", "fn main() {}")
        .holding("examples/run.rs", "fn main() {}")
        .holding("examples/notes.md", "")
        .holding("tests/checks.rs", "")
        .holding("benches/speed.rs", "");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(targets(&fixture).len(), 7);
}

#[test]
fn a_package_turning_off_its_library_and_build_script_has_neither() {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &gate("2021", "autolib = false\nbuild = false\n"),
        )
        .holding("src/lib.rs", "")
        .holding("src/main.rs", "fn main() {}")
        .holding("build.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        targets(&fixture),
        BTreeSet::from([(
            "gate".to_owned(),
            vec!["bin".to_owned()],
            beneath("src/main.rs")
        )])
    );
}
