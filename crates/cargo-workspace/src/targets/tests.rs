use std::collections::BTreeSet;

use crate::seeders::{Fixture, package_with};
use crate::{LoadRefusal, TargetKind, TargetSource, UnsupportedLayout};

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
fn a_discovered_binary_gives_way_to_a_declared_one_of_its_name() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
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
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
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
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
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
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "\n[[bin]]\nname = \"nowhere\"\n"),
        )
        .holding("src/main.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_declared_library_with_no_file_to_infer_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "\n[lib]\nname = \"core\"\n"),
        )
        .holding("src/main.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn two_binaries_of_one_name_are_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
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
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate-keeper",
                "\n[lib]\ncrate-type = [\"rlib\", \"cdylib\"]\n",
            ),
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
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "autolib = false\nbuild = false\n"),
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

fn refused_for(fixture: &Fixture) -> Option<UnsupportedLayout> {
    match fixture.loaded() {
        Err(LoadRefusal::LayoutUnsupported { manifest, layout }) if manifest == "Cargo.toml" => {
            Some(layout)
        }
        Ok(_) | Err(_) => None,
    }
}

#[test]
fn a_package_forcing_its_build_script_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "build = true\n"),
        )
        .holding("src/lib.rs", "")
        .holding("build.rs", "fn main() {}");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::ForcedBuildScript)
    );
}

#[test]
fn a_macro_library_stating_its_crate_type_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
                "\n[lib]\nproc-macro = true\ncrate-type = [\"rlib\"]\n",
            ),
        )
        .holding("src/lib.rs", "");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::MacroWithCrateType)
    );
}

#[test]
fn a_library_saying_it_is_no_macro_loads_as_the_crate_types_it_states() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
                "\n[lib]\nproc-macro = false\ncrate-type = [\"cdylib\", \"rlib\"]\n",
            ),
        )
        .holding("src/lib.rs", "");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        targets(&fixture),
        BTreeSet::from([(
            "gate".to_owned(),
            vec!["cdylib".to_owned(), "rlib".to_owned()],
            beneath("src/lib.rs")
        )])
    );
}

#[test]
fn a_target_stating_an_edition_of_its_own_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
                "\n[[test]]\nname = \"checks\"\nedition = \"2021\"\n",
            ),
        )
        .holding("src/lib.rs", "")
        .holding("tests/checks.rs", "");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::TargetEdition)
    );
}

#[test]
fn a_library_stating_an_edition_of_its_own_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "\n[lib]\nedition = \"2024\"\n"),
        )
        .holding("src/lib.rs", "");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::TargetEdition)
    );
}

#[test]
fn a_file_or_folder_named_with_a_leading_dot_is_never_a_target() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", &package_with(&mut seeding, "gate", ""))
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/.draft.rs", "fn main() {}")
        .holding("src/bin/.scratch/main.rs", "fn main() {}")
        .holding("examples/.walk.rs", "fn main() {}")
        .holding("tests/.checks.rs", "")
        .holding("benches/.speed/main.rs", "");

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

#[test]
fn two_discovered_binaries_of_one_name_are_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", &package_with(&mut seeding, "gate", ""))
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/tool.rs", "fn main() {}")
        .holding("src/bin/tool/main.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_discovered_binary_named_as_the_package_beside_its_main_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", &package_with(&mut seeding, "gate", ""))
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/gate.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_declared_test_whose_name_matches_two_files_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "\n[[test]]\nname = \"checks\"\n"),
        )
        .holding("src/lib.rs", "")
        .holding("tests/checks.rs", "")
        .holding("tests/checks/main.rs", "");

    assert!(refused_as_unparsable(&fixture));
}

#[test]
fn a_declared_binary_whose_name_matches_two_files_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "\n[[bin]]\nname = \"tool\"\n"),
        )
        .holding("src/bin/tool.rs", "fn main() {}")
        .holding("src/bin/tool/main.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_build_script_at_a_stated_path_is_named_after_its_file() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "build = \"tools/generate.rs\"\n"),
        )
        .holding("src/lib.rs", "")
        .holding("tools/generate.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert!(targets(&fixture).contains(&(
        "build-script-generate".to_owned(),
        vec!["custom-build".to_owned()],
        beneath("tools/generate.rs")
    )));
}

#[test]
fn a_package_holding_only_a_build_script_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "autolib = false\nautobins = false\n"),
        )
        .holding("src/lib.rs", "")
        .holding("build.rs", "fn main() {}");

    assert!(refused_as_unparsable(&fixture));
    assert_eq!(fixture.differences_from_cargo_at(""), []);
}

#[test]
fn a_package_holding_only_an_example_loads() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "autolib = false\n"),
        )
        .holding("src/lib.rs", "")
        .holding("examples/walk.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(targets(&fixture).len(), 1);
}

fn harnesses(fixture: &Fixture) -> BTreeSet<(String, bool)> {
    fixture
        .workspace()
        .members()
        .flat_map(|member| member.targets().to_vec())
        .map(|target| (target.name().to_owned(), target.harness()))
        .collect()
}

#[test]
fn a_test_turning_off_its_harness_has_none() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                &mut seeding,
                "gate",
                "\n[[test]]\nname = \"checks\"\nharness = false\n\n\
                 [[bench]]\nname = \"speed\"\nharness = false\n",
            ),
        )
        .holding("src/lib.rs", "")
        .holding("tests/checks.rs", "fn main() {}")
        .holding("benches/speed.rs", "fn main() {}");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        harnesses(&fixture),
        BTreeSet::from([
            ("gate".to_owned(), true),
            ("checks".to_owned(), false),
            ("speed".to_owned(), false),
        ])
    );
}

#[test]
fn a_target_saying_nothing_of_its_harness_has_one() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(&mut seeding, "gate", "\n[[test]]\nname = \"checks\"\n"),
        )
        .holding("src/lib.rs", "")
        .holding("tests/checks.rs", "")
        .holding("benches/speed.rs", "");

    assert_eq!(fixture.differences_from_cargo_at(""), []);
    assert_eq!(
        harnesses(&fixture),
        BTreeSet::from([
            ("gate".to_owned(), true),
            ("checks".to_owned(), true),
            ("speed".to_owned(), true),
        ])
    );
}

mod generated;
