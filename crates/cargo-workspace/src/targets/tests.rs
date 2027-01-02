use std::collections::BTreeSet;

use seeding::Seeding;

use crate::seeders::{Fixture, Written, package_with};
use crate::{LoadRefusal, TargetKind, TargetSource, UnsupportedLayout};

pub(crate) const WRITTEN: [Written; 18] = [
    a_binary_declared_elsewhere_by_the_packages_name,
    a_binary_declared_at_the_main_file_by_another_name,
    targets_declared_without_paths_and_discovery_off,
    a_binary_declared_with_no_file_to_infer,
    a_library_declared_with_no_file_to_infer,
    two_binaries_declared_by_one_name,
    every_kind_of_target,
    a_library_and_a_build_script_turned_off,
    a_library_saying_it_is_no_macro,
    files_and_folders_named_with_a_leading_dot,
    two_binaries_discovered_by_one_name,
    a_binary_discovered_by_the_packages_name_beside_its_main,
    a_binary_declared_by_a_name_two_files_match,
    a_build_script_at_a_stated_path,
    a_build_script_and_nothing_else,
    an_example_and_nothing_else,
    a_test_and_a_bench_turning_off_their_harness,
    a_test_and_a_bench_saying_nothing_of_their_harness,
];

fn a_gate(seeding: &mut Seeding, rest: &str) -> Fixture {
    Fixture::new().holding("Cargo.toml", &package_with(seeding, "gate", rest))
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

fn target(name: &str, kinds: &[&str], path: &str) -> (String, Vec<String>, TargetSource) {
    (
        name.to_owned(),
        kinds.iter().map(|kind| (*kind).to_owned()).collect(),
        beneath(path),
    )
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

fn a_binary_declared_elsewhere_by_the_packages_name(seeding: &mut Seeding) -> Fixture {
    a_gate(
        seeding,
        "\n[[bin]]\nname = \"gate\"\npath = \"src/cli.rs\"\n",
    )
    .holding("src/main.rs", "fn main() {}")
    .holding("src/cli.rs", "fn main() {}")
}

#[test]
fn a_discovered_binary_gives_way_to_a_declared_one_of_its_name() {
    let fixture = a_binary_declared_elsewhere_by_the_packages_name(&mut seeding::seeding!());

    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([("gate".to_owned(), beneath("src/cli.rs"))])
    );
}

fn a_binary_declared_at_the_main_file_by_another_name(seeding: &mut Seeding) -> Fixture {
    a_gate(
        seeding,
        "\n[[bin]]\nname = \"other\"\npath = \"src/main.rs\"\n",
    )
    .holding("src/main.rs", "fn main() {}")
}

#[test]
fn a_discovered_binary_gives_way_to_a_declared_one_at_its_path() {
    let fixture = a_binary_declared_at_the_main_file_by_another_name(&mut seeding::seeding!());

    assert_eq!(
        binaries(&fixture),
        BTreeSet::from([("other".to_owned(), beneath("src/main.rs"))])
    );
}

fn targets_declared_without_paths_and_discovery_off(seeding: &mut Seeding) -> Fixture {
    a_gate(
        seeding,
        "autobins = false\nautotests = false\n\n[[bin]]\nname = \"gate\"\n\n\
         [[bin]]\nname = \"b2\"\n\n[[test]]\nname = \"checks\"\n",
    )
    .holding("src/main.rs", "fn main() {}")
    .holding("src/bin/b2.rs", "fn main() {}")
    .holding("src/bin/b3/main.rs", "fn main() {}")
    .holding("tests/checks.rs", "")
    .holding("tests/other.rs", "")
}

#[test]
fn a_declared_target_with_no_path_is_given_the_path_cargo_infers_with_discovery_off() {
    let fixture = targets_declared_without_paths_and_discovery_off(&mut seeding::seeding!());

    assert_eq!(
        targets(&fixture),
        BTreeSet::from([
            target("gate", &["bin"], "src/main.rs"),
            target("b2", &["bin"], "src/bin/b2.rs"),
            target("checks", &["test"], "tests/checks.rs"),
        ])
    );
}

fn a_binary_declared_with_no_file_to_infer(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "\n[[bin]]\nname = \"nowhere\"\n").holding("src/main.rs", "fn main() {}")
}

#[test]
fn a_declared_binary_whose_file_cannot_be_inferred_is_refused() {
    let fixture = a_binary_declared_with_no_file_to_infer(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_library_declared_with_no_file_to_infer(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "\n[lib]\nname = \"core\"\n").holding("src/main.rs", "fn main() {}")
}

#[test]
fn a_declared_library_with_no_file_to_infer_is_refused() {
    let fixture = a_library_declared_with_no_file_to_infer(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn two_binaries_declared_by_one_name(seeding: &mut Seeding) -> Fixture {
    a_gate(
        seeding,
        "\n[[bin]]\nname = \"x\"\npath = \"src/bin/a.rs\"\n\n\
         [[bin]]\nname = \"x\"\npath = \"src/bin/b.rs\"\n",
    )
    .holding("src/bin/a.rs", "fn main() {}")
    .holding("src/bin/b.rs", "fn main() {}")
}

#[test]
fn two_binaries_of_one_name_are_refused() {
    let fixture = two_binaries_declared_by_one_name(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn every_kind_of_target(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            &package_with(
                seeding,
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
        .holding("benches/speed.rs", "")
}

#[test]
fn every_kind_of_target_is_discovered_where_cargo_looks() {
    let fixture = every_kind_of_target(&mut seeding::seeding!());

    assert_eq!(
        targets(&fixture),
        BTreeSet::from([
            target("gate_keeper", &["rlib", "cdylib"], "src/lib.rs"),
            target("gate-keeper", &["bin"], "src/main.rs"),
            target("build-script-build", &["custom-build"], "build.rs"),
            target("walk", &["example"], "examples/walk/main.rs"),
            target("run", &["example"], "examples/run.rs"),
            target("checks", &["test"], "tests/checks.rs"),
            target("speed", &["bench"], "benches/speed.rs"),
        ])
    );
}

fn a_library_and_a_build_script_turned_off(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "autolib = false\nbuild = false\n")
        .holding("src/lib.rs", "")
        .holding("src/main.rs", "fn main() {}")
        .holding("build.rs", "fn main() {}")
}

#[test]
fn a_package_turning_off_its_library_and_build_script_has_neither() {
    let fixture = a_library_and_a_build_script_turned_off(&mut seeding::seeding!());

    assert_eq!(
        targets(&fixture),
        BTreeSet::from([target("gate", &["bin"], "src/main.rs")])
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
    let fixture = a_gate(&mut seeding::seeding!(), "build = true\n")
        .holding("src/lib.rs", "")
        .holding("build.rs", "fn main() {}");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::ForcedBuildScript)
    );
}

#[test]
fn a_macro_library_stating_its_crate_type_is_refused_as_an_unsupported_layout() {
    let fixture = a_gate(
        &mut seeding::seeding!(),
        "\n[lib]\nproc-macro = true\ncrate-type = [\"rlib\"]\n",
    )
    .holding("src/lib.rs", "");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::MacroWithCrateType)
    );
}

fn a_library_saying_it_is_no_macro(seeding: &mut Seeding) -> Fixture {
    a_gate(
        seeding,
        "\n[lib]\nproc-macro = false\ncrate-type = [\"cdylib\", \"rlib\"]\n",
    )
    .holding("src/lib.rs", "")
}

#[test]
fn a_library_saying_it_is_no_macro_loads_as_the_crate_types_it_states() {
    let fixture = a_library_saying_it_is_no_macro(&mut seeding::seeding!());

    assert_eq!(
        targets(&fixture),
        BTreeSet::from([target("gate", &["cdylib", "rlib"], "src/lib.rs")])
    );
}

#[test]
fn a_target_stating_an_edition_of_its_own_is_refused_as_an_unsupported_layout() {
    let fixture = a_gate(
        &mut seeding::seeding!(),
        "\n[[test]]\nname = \"checks\"\nedition = \"2021\"\n",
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
    let fixture =
        a_gate(&mut seeding::seeding!(), "\n[lib]\nedition = \"2024\"\n").holding("src/lib.rs", "");

    assert_eq!(
        refused_for(&fixture),
        Some(UnsupportedLayout::TargetEdition)
    );
}

fn files_and_folders_named_with_a_leading_dot(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "")
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/.draft.rs", "fn main() {}")
        .holding("src/bin/.scratch/main.rs", "fn main() {}")
        .holding("examples/.walk.rs", "fn main() {}")
        .holding("tests/.checks.rs", "")
        .holding("benches/.speed/main.rs", "")
}

#[test]
fn a_file_or_folder_named_with_a_leading_dot_is_never_a_target() {
    let fixture = files_and_folders_named_with_a_leading_dot(&mut seeding::seeding!());

    assert_eq!(
        targets(&fixture),
        BTreeSet::from([target("gate", &["bin"], "src/main.rs")])
    );
}

fn two_binaries_discovered_by_one_name(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "")
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/tool.rs", "fn main() {}")
        .holding("src/bin/tool/main.rs", "fn main() {}")
}

#[test]
fn two_discovered_binaries_of_one_name_are_refused() {
    let fixture = two_binaries_discovered_by_one_name(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_binary_discovered_by_the_packages_name_beside_its_main(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "")
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/gate.rs", "fn main() {}")
}

#[test]
fn a_discovered_binary_named_as_the_package_beside_its_main_is_refused() {
    let fixture =
        a_binary_discovered_by_the_packages_name_beside_its_main(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

#[test]
fn a_declared_test_whose_name_matches_two_files_is_refused() {
    let fixture = a_gate(&mut seeding::seeding!(), "\n[[test]]\nname = \"checks\"\n")
        .holding("src/lib.rs", "")
        .holding("tests/checks.rs", "")
        .holding("tests/checks/main.rs", "");

    assert!(fixture.refused_as_unparsable());
}

fn a_binary_declared_by_a_name_two_files_match(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "\n[[bin]]\nname = \"tool\"\n")
        .holding("src/bin/tool.rs", "fn main() {}")
        .holding("src/bin/tool/main.rs", "fn main() {}")
}

#[test]
fn a_declared_binary_whose_name_matches_two_files_is_refused() {
    let fixture = a_binary_declared_by_a_name_two_files_match(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_build_script_at_a_stated_path(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "build = \"tools/generate.rs\"\n")
        .holding("src/lib.rs", "")
        .holding("tools/generate.rs", "fn main() {}")
}

#[test]
fn a_build_script_at_a_stated_path_is_named_after_its_file() {
    let fixture = a_build_script_at_a_stated_path(&mut seeding::seeding!());

    assert!(targets(&fixture).contains(&target(
        "build-script-generate",
        &["custom-build"],
        "tools/generate.rs"
    )));
}

fn a_build_script_and_nothing_else(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "autolib = false\nautobins = false\n")
        .holding("src/lib.rs", "")
        .holding("build.rs", "fn main() {}")
}

#[test]
fn a_package_holding_only_a_build_script_is_refused() {
    let fixture = a_build_script_and_nothing_else(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn an_example_and_nothing_else(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "autolib = false\n")
        .holding("src/lib.rs", "")
        .holding("examples/walk.rs", "fn main() {}")
}

#[test]
fn a_package_holding_only_an_example_loads() {
    let fixture = an_example_and_nothing_else(&mut seeding::seeding!());

    assert_eq!(
        targets(&fixture),
        BTreeSet::from([target("walk", &["example"], "examples/walk.rs")])
    );
}

fn harnesses(fixture: &Fixture) -> BTreeSet<(String, bool)> {
    fixture
        .workspace()
        .members()
        .flat_map(|member| member.targets().to_vec())
        .map(|target| (target.name().to_owned(), target.harness()))
        .collect()
}

fn a_test_and_a_bench_turning_off_their_harness(seeding: &mut Seeding) -> Fixture {
    a_gate(
        seeding,
        "\n[[test]]\nname = \"checks\"\nharness = false\n\n\
         [[bench]]\nname = \"speed\"\nharness = false\n",
    )
    .holding("src/lib.rs", "")
    .holding("tests/checks.rs", "fn main() {}")
    .holding("benches/speed.rs", "fn main() {}")
}

#[test]
fn a_test_turning_off_its_harness_has_none() {
    let fixture = a_test_and_a_bench_turning_off_their_harness(&mut seeding::seeding!());

    assert_eq!(
        harnesses(&fixture),
        BTreeSet::from([
            ("gate".to_owned(), true),
            ("checks".to_owned(), false),
            ("speed".to_owned(), false),
        ])
    );
}

fn a_test_and_a_bench_saying_nothing_of_their_harness(seeding: &mut Seeding) -> Fixture {
    a_gate(seeding, "\n[[test]]\nname = \"checks\"\n")
        .holding("src/lib.rs", "")
        .holding("tests/checks.rs", "")
        .holding("benches/speed.rs", "")
}

#[test]
fn a_target_saying_nothing_of_its_harness_has_one() {
    let fixture = a_test_and_a_bench_saying_nothing_of_their_harness(&mut seeding::seeding!());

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
