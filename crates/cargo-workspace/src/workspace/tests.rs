use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use seeding::Seeding;

use crate::files::{Disk, Files, Listing, Undecodable};
use crate::loading::load;
use crate::seeders::{Fixture, Written, locked, named, package, package_with};
use crate::{
    Binding, Build, DependencyKind, EDITION, Fault, LoadRefusal, LockRefusal, Member,
    MemberDirectory, Reached, Resolver, TargetSource, Test, UnsupportedLayout,
};

pub(crate) const WRITTEN: [Written; 47] = [
    |seeding| a_lone_package(seeding, "gate"),
    a_path_dependency_beneath_the_root_unlisted,
    a_member_git_is_told_to_ignore,
    members_nested_in_a_root_package,
    a_virtual_root_listing_one_member,
    a_gate_depending_on_each_kind,
    a_gate_depending_on_a_package_with_a_dev_dependency,
    a_locked_gate,
    |seeding| a_locked_gate_before_and_after_its_dev_dependency_moves(seeding).1,
    a_gate_inheriting_its_lints,
    a_root_package_stating_no_resolver,
    a_virtual_root_stating_resolver_two,
    |_| a_gate_inheriting_the_version("0.1.0"),
    |seeding| a_root_setting_the_release_level(&package(seeding, "gate"), 2),
    a_member_declaring_one_of_its_binaries,
    a_gate_stating_its_metadata,
    a_gate_stating_metadata_its_reader_does_not_know,
    |_| a_manifest_that_is_not_toml(),
    |_| a_listed_member_holding_no_manifest(),
    a_lock_that_does_not_parse,
    a_gate_locked_without_its_entry,
    |seeding| a_gate_naming_the_dependency(seeding, "ghost"),
    |seeding| a_gate_naming_the_dependency(seeding, "itoa 1.0.14"),
    |seeding| a_gate_naming_the_dependency(seeding, "itoa"),
    |_| a_package_stating_the_edition("2077"),
    |_| a_package_inheriting_the_edition("2077"),
    |_| a_package_inheriting_the_edition(EDITION),
    a_dependency_inheriting_a_key_the_workspace_does_not_hold,
    a_platform_dependency_inheriting_a_key_the_workspace_does_not_hold,
    a_gate_inheriting_lints_the_workspace_does_not_hold,
    a_path_dependency_on_a_directory_holding_no_manifest,
    a_binary_named_for_a_directory_cargo_builds_into,
    a_gate_reaching_a_package_inheriting_from_a_nested_workspace,
    a_glob_excluding_one_of_three_directories,
    a_glob_excluding_all_but_one_package,
    a_virtual_root_stating_no_resolver,
    an_outside_package_inheriting_from_a_workspace_of_another_edition,
    targets_whose_files_lie_outside_the_root,
    a_build_dependency_table_spelled_with_an_underscore,
    a_platform_table_spelled_with_an_underscore,
    a_dependency_table_spelled_both_ways,
    a_library_crate_type_spelled_with_an_underscore,
    a_path_dependency_beneath_a_listed_member_an_exclusion_holds,
    a_path_dependency_an_exclusion_holds_beneath_a_glob,
    a_root_excluding_itself,
    a_vendored_package_whose_dev_dependency_is_absent,
    a_vendored_package_whose_dev_dependency_climbs_out,
];

fn directories(reached: &[Reached<'_>]) -> Vec<String> {
    reached
        .iter()
        .map(|reached| reached.directory().as_str().to_owned())
        .collect()
}

fn a_lone_package(seeding: &mut Seeding, name: &str) -> Fixture {
    Fixture::new().package("", &package(seeding, name))
}

#[test]
fn a_lone_package_loads_as_a_workspace_of_one() {
    let mut seeding = seeding::seeding!();
    let name = seeding::a_file_name(&mut seeding);
    let fixture = a_lone_package(&mut seeding, &name);

    let workspace = fixture.workspace();

    assert_eq!(
        workspace
            .members()
            .map(|member| member.name().to_string())
            .collect::<Vec<_>>(),
        [name]
    );
}

fn a_glob_excluding_one_of_three_directories(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/*\"]\nexclude = [\"tools/parked\"]\n",
        )
        .package("tools/gate", &package(seeding, "gate"))
        .package("tools/ledger", &package(seeding, "ledger"))
        .package("tools/parked", &package(seeding, "parked"))
        .holding("tools/README.md", "")
}

#[test]
fn a_member_glob_admits_every_directory_beneath_it_but_the_excluded_ones() {
    let fixture = a_glob_excluding_one_of_three_directories(&mut seeding::seeding!());

    assert_eq!(fixture.member_directories(), ["tools/gate", "tools/ledger"]);
}

fn a_glob_excluding_all_but_one_package(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/vendored\"]\n",
        )
        .package("crates/gate", &package(seeding, "gate"))
        .package("crates/vendored", &package(seeding, "vendored"))
}

#[test]
fn a_package_an_exclusion_names_beneath_a_member_glob_is_no_member() {
    let fixture = a_glob_excluding_all_but_one_package(&mut seeding::seeding!());

    assert_eq!(fixture.member_directories(), ["crates/gate"]);
}

fn a_path_dependency_on_a_directory_holding_no_manifest(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/gate\"]\n")
        .package(
            "tools/gate",
            &format!(
                "{}[dependencies]\nshared = {{ path = \"../shared\" }}\n",
                package(seeding, "gate")
            ),
        )
}

fn a_path_dependency_beneath_the_root_unlisted(seeding: &mut Seeding) -> Fixture {
    a_path_dependency_on_a_directory_holding_no_manifest(seeding)
        .package("tools/shared", &package(seeding, "shared"))
}

#[test]
fn a_path_dependency_beneath_the_root_becomes_a_member_unlisted() {
    let fixture = a_path_dependency_beneath_the_root_unlisted(&mut seeding::seeding!());

    let workspace = fixture.workspace();

    assert!(workspace.member(&named("shared")).is_some());
}

fn a_member_git_is_told_to_ignore(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(".gitignore", "/tools/\n")
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package("tools/gate", &package(seeding, "gate"))
}

#[test]
fn a_directory_git_is_told_to_ignore_is_a_member_of_the_working_tree() {
    let fixture = a_member_git_is_told_to_ignore(&mut seeding::seeding!());

    assert_eq!(fixture.member_directories(), ["tools/gate"]);
}

fn members_nested_in_a_root_package(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            &format!(
                "{}[workspace]\nmembers = [\"tools/gate\", \"tools/gate/inner\"]\n",
                package(seeding, "root")
            ),
        )
        .holding("src/lib.rs", "")
        .package("tools/gate", &package(seeding, "gate"))
        .package("tools/gate/inner", &package(seeding, "inner"))
}

#[test]
fn a_path_is_owned_by_the_member_whose_directory_holds_it_most_nearly() {
    let fixture = members_nested_in_a_root_package(&mut seeding::seeding!());
    let workspace = fixture.workspace();
    let owner = |path: &str| {
        workspace
            .owner_of(Path::new(path))
            .map(|member| member.name().to_string())
    };

    assert_eq!(
        owner("tools/gate/inner/src/lib.rs").as_deref(),
        Some("inner")
    );
    assert_eq!(owner("tools/gate/src/lib.rs").as_deref(), Some("gate"));
    assert_eq!(owner("tools/gateway/notes.md").as_deref(), Some("root"));
}

fn a_virtual_root_listing_one_member(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/gate\"]\n")
        .package("tools/gate", &package(seeding, "gate"))
}

#[test]
fn a_path_beneath_no_member_of_a_virtual_workspace_has_no_owner() {
    let fixture = a_virtual_root_listing_one_member(&mut seeding::seeding!());

    assert!(
        fixture
            .workspace()
            .owner_of(Path::new("docs/notes.md"))
            .is_none()
    );
}

fn a_gate_depending_on_each_kind(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/*\"]\nexclude = [\"tools/vendored\"]\n\n\
             [workspace.dependencies]\nshared = { path = \"tools/shared\" }\n",
        )
        .package(
            "tools/gate",
            &format!(
                "{}[dependencies]\nshared.workspace = true\n\n\
                 [build-dependencies]\nvendored = {{ path = \"../vendored\" }}\n\n\
                 [dev-dependencies]\nfixtures = {{ path = \"../fixtures\" }}\n",
                package(seeding, "gate")
            ),
        )
        .package(
            "tools/shared",
            &format!(
                "{}[dev-dependencies]\nfixtures = {{ path = \"../fixtures\" }}\n",
                package(seeding, "shared")
            ),
        )
        .package("tools/fixtures", &package(seeding, "fixtures"))
        .package(
            "tools/vendored",
            &format!(
                "{}[dependencies]\nunder = {{ path = \"under\" }}\n",
                package(seeding, "vendored")
            ),
        )
        .package("tools/vendored/under", &package(seeding, "under"))
}

fn directories_the_gate_builds_on(fixture: &Fixture) -> Vec<String> {
    let workspace = fixture.workspace();
    let gate = workspace.member(&named("gate")).expect("the gate");
    directories(&workspace.closure::<Build>(gate))
}

#[test]
fn a_build_closure_reaches_normal_and_build_dependencies_but_no_dev_dependency() {
    let fixture = a_gate_depending_on_each_kind(&mut seeding::seeding!());

    assert_eq!(
        directories_the_gate_builds_on(&fixture),
        ["tools/shared", "tools/vendored", "tools/vendored/under"]
    );
}

#[test]
fn a_test_closure_adds_the_members_own_dev_dependencies() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_depending_on_each_kind(&mut seeding);
    let workspace = fixture.workspace();
    let gate = workspace.member(&named("gate")).expect("the gate");

    assert_eq!(
        directories(&workspace.closure::<Test>(gate)),
        [
            "tools/fixtures",
            "tools/shared",
            "tools/vendored",
            "tools/vendored/under"
        ]
    );
}

fn a_gate_depending_on_a_package_with_a_dev_dependency(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package(
            "tools/gate",
            &format!(
                "{}[dependencies]\nshared = {{ path = \"../shared\" }}\n",
                package(seeding, "gate")
            ),
        )
        .package(
            "tools/shared",
            &format!(
                "{}[dev-dependencies]\nfixtures = {{ path = \"../fixtures\" }}\n",
                package(seeding, "shared")
            ),
        )
        .package("tools/fixtures", &package(seeding, "fixtures"))
}

#[test]
fn a_test_closure_leaves_out_the_dev_dependencies_of_what_it_reaches() {
    let gate = a_gate_depending_on_a_package_with_a_dev_dependency(&mut seeding::seeding!());
    let reaching = gate.workspace();

    assert_eq!(
        directories(&reaching.closure::<Test>(reaching.member(&named("gate")).expect("the gate"))),
        ["tools/shared"]
    );
}

#[test]
fn an_excluded_directory_a_closure_reaches_is_reached_outside_the_workspace() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_depending_on_each_kind(&mut seeding);
    let workspace = fixture.workspace();
    let gate = workspace.member(&named("gate")).expect("the gate");

    let reached = workspace.closure::<Build>(gate);

    let outside: Vec<&MemberDirectory> = reached
        .iter()
        .filter_map(|reached| match reached {
            Reached::Outside(directory) => Some(directory),
            Reached::Member(_) => None,
        })
        .collect();
    assert_eq!(
        outside
            .iter()
            .map(|directory| directory.as_str())
            .collect::<Vec<_>>(),
        ["tools/vendored", "tools/vendored/under"]
    );
}

fn a_gate_lock(seeding: &mut Seeding, dev_version: &str) -> String {
    locked(
        seeding,
        &[
            ("gate", "0.1.0", false, &["itoa", "ryu"]),
            ("itoa", "1.0.15", true, &[]),
            ("ryu", dev_version, true, &[]),
        ],
    )
}

fn a_gate_locked_as(gate: &str, lock: &str) -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/gate\"]\n")
        .package(
            "tools/gate",
            &format!(
                "{gate}[dependencies]\nnumbers = {{ package = \"itoa\", version = \"1\" }}\n\n\
                 [dev-dependencies]\nryu = \"1\"\n"
            ),
        )
        .holding("Cargo.lock", lock)
}

fn a_locked_gate(seeding: &mut Seeding) -> Fixture {
    let gate = package(seeding, "gate");
    a_gate_locked_as(&gate, &a_gate_lock(seeding, "1.0.20"))
}

fn a_locked_gate_before_and_after_its_dev_dependency_moves(
    seeding: &mut Seeding,
) -> (Fixture, Fixture) {
    let gate = package(seeding, "gate");
    let before = a_gate_lock(seeding, "1.0.20");
    let after = before.replace(
        "name = \"ryu\"\nversion = \"1.0.20\"",
        "name = \"ryu\"\nversion = \"1.0.21\"",
    );
    assert_ne!(before, after, "the dev-dependency moved");
    (
        a_gate_locked_as(&gate, &before),
        a_gate_locked_as(&gate, &after),
    )
}

#[test]
fn a_change_to_a_dev_dependency_alone_leaves_the_build_lock_closure_equal() {
    let mut seeding = seeding::seeding!();
    let (before, after) = a_locked_gate_before_and_after_its_dev_dependency_moves(&mut seeding);
    let (before, after) = (before.workspace(), after.workspace());
    let closure = |workspace: &crate::Workspace<crate::WorkingTree>| {
        workspace
            .locked()
            .expect("the lock reads")
            .expect("a lock")
            .lock_closure::<Build>(workspace.member(&named("gate")).expect("the gate"))
    };

    assert_eq!(closure(&before), closure(&after));
}

#[test]
fn a_change_to_a_dev_dependency_alone_changes_the_test_lock_closure() {
    let mut seeding = seeding::seeding!();
    let (before, after) = a_locked_gate_before_and_after_its_dev_dependency_moves(&mut seeding);
    let (before, after) = (before.workspace(), after.workspace());
    let closure = |workspace: &crate::Workspace<crate::WorkingTree>| {
        workspace
            .locked()
            .expect("the lock reads")
            .expect("a lock")
            .lock_closure::<Test>(workspace.member(&named("gate")).expect("the gate"))
    };

    assert_ne!(closure(&before), closure(&after));
}

#[test]
fn a_lock_closure_serialises_each_package_with_the_dependencies_it_locks() {
    let fixture = a_locked_gate(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    let closure = workspace
        .locked()
        .expect("the lock reads")
        .expect("a lock")
        .lock_closure::<Test>(workspace.member(&named("gate")).expect("the gate"));
    let serialised = serde_json::to_value(&closure).expect("it serialises");

    assert_eq!(serialised[0]["name"], "gate");
    assert_eq!(serialised[0]["version"], "0.1.0");
    assert_eq!(
        serialised[0]["dependencies"],
        serde_json::json!([
            { "name": "itoa", "version": "1.0.15" },
            { "name": "ryu", "version": "1.0.20" },
        ])
    );
}

fn a_gate_inheriting_its_lints(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/gate\"]\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n",
        )
        .package(
            "tools/gate",
            &package_with(seeding, "gate", "\n[lints]\nworkspace = true\n"),
        )
}

#[test]
fn a_binding_serialises_its_resolver_and_what_its_member_inherits() {
    let fixture = a_gate_inheriting_its_lints(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    let serialised = serde_json::to_value(
        workspace
            .member(&named("gate"))
            .expect("the gate")
            .binding(),
    )
    .expect("it serialises");

    assert_eq!(serialised["resolver"], "V1");
    assert_eq!(
        serialised["inherited"]["workspace.lints"],
        serde_json::json!({ "rust": { "unsafe_code": "forbid" } })
    );
}

#[test]
fn a_build_lock_closure_follows_a_renamed_dependency_by_the_package_it_names() {
    let fixture = a_locked_gate(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    let closure = workspace
        .locked()
        .expect("the lock reads")
        .expect("a lock")
        .lock_closure::<Build>(workspace.member(&named("gate")).expect("the gate"));

    assert_eq!(
        closure
            .packages()
            .iter()
            .map(|package| package.name.to_string())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["gate".to_owned(), "itoa".to_owned()])
    );
}

#[test]
fn a_workspace_without_a_lock_offers_no_lock_closure() {
    let fixture = a_lone_package(&mut seeding::seeding!(), "gate");

    assert!(
        fixture
            .workspace()
            .locked()
            .expect("no lock is no refusal")
            .is_none()
    );
}

fn resolver_of_the_gate(fixture: &Fixture) -> Resolver {
    fixture
        .workspace()
        .member(&named("gate"))
        .expect("the gate")
        .binding()
        .resolver()
}

fn a_virtual_root_stating_no_resolver(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package("tools/gate", &package(seeding, "gate"))
}

#[test]
fn a_virtual_root_stating_no_resolver_binds_every_member_to_resolver_one() {
    let fixture = a_virtual_root_stating_no_resolver(&mut seeding::seeding!());

    assert_eq!(resolver_of_the_gate(&fixture), Resolver::V1);
}

fn a_root_package_stating_no_resolver(seeding: &mut Seeding) -> Fixture {
    Fixture::new().package("", &package_with(seeding, "gate", "\n[workspace]\n"))
}

#[test]
fn a_root_package_stating_no_resolver_binds_the_resolver_its_edition_implies() {
    let fixture = a_root_package_stating_no_resolver(&mut seeding::seeding!());

    assert_eq!(resolver_of_the_gate(&fixture), Resolver::V3);
}

fn a_virtual_root_stating_resolver_two(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/*\"]\nresolver = \"2\"\n",
        )
        .package("tools/gate", &package(seeding, "gate"))
}

#[test]
fn a_resolver_the_root_states_binds_every_member() {
    let fixture = a_virtual_root_stating_resolver_two(&mut seeding::seeding!());

    assert_eq!(resolver_of_the_gate(&fixture), Resolver::V2);
}

fn binding_of_the_gate(fixture: &Fixture) -> Binding {
    fixture
        .workspace()
        .member(&named("gate"))
        .expect("the gate")
        .binding()
        .clone()
}

fn a_gate_inheriting_the_version(version: &str) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"tools/*\"]\nresolver = \"3\"\n\n\
                 [workspace.package]\nversion = \"{version}\"\nedition = \"2024\"\n"
            ),
        )
        .package(
            "tools/gate",
            "[package]\nname = \"gate\"\nversion.workspace = true\nedition.workspace = true\n",
        )
}

#[test]
fn a_member_inheriting_a_key_is_bound_by_the_value_its_workspace_holds() {
    assert_ne!(
        binding_of_the_gate(&a_gate_inheriting_the_version("0.1.0")),
        binding_of_the_gate(&a_gate_inheriting_the_version("0.2.0"))
    );
}

fn a_root_setting_the_release_level(gate: &str, level: u8) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"tools/*\"]\n\n[profile.release]\nopt-level = {level}\n"
            ),
        )
        .package("tools/gate", gate)
}

#[test]
fn a_profile_set_at_the_root_binds_every_member() {
    let gate = package(&mut seeding::seeding!(), "gate");

    assert_ne!(
        binding_of_the_gate(&a_root_setting_the_release_level(&gate, 2)),
        binding_of_the_gate(&a_root_setting_the_release_level(&gate, 3))
    );
}

fn a_member_declaring_one_of_its_binaries(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .package(
            "",
            &format!(
                "{}[[bin]]\nname = \"census\"\npath = \"src/bin/census.rs\"\n",
                package(seeding, "mining")
            ),
        )
        .holding("src/main.rs", "fn main() {}")
        .holding("src/bin/census.rs", "fn main() {}")
        .holding("src/bin/sweep.rs", "fn main() {}")
}

#[test]
fn a_member_declaring_binaries_has_them_and_the_one_its_main_file_implies() {
    let fixture = a_member_declaring_one_of_its_binaries(&mut seeding::seeding!());

    let workspace = fixture.workspace();

    assert_eq!(
        workspace
            .member(&named("mining"))
            .expect("mining")
            .binaries()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["census", "mining", "sweep"]
    );
}

#[test]
fn a_dependency_records_its_kind_and_the_name_it_is_imported_as() {
    let fixture = a_locked_gate(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    let dependencies: Vec<(String, String, DependencyKind)> = workspace
        .member(&named("gate"))
        .expect("the gate")
        .dependencies()
        .iter()
        .map(|dependency| {
            (
                dependency.package().to_string(),
                dependency.imported_as(),
                dependency.kind(),
            )
        })
        .collect();

    assert_eq!(
        dependencies,
        [
            (
                "itoa".to_owned(),
                "numbers".to_owned(),
                DependencyKind::Normal
            ),
            (
                "ryu".to_owned(),
                "ryu".to_owned(),
                DependencyKind::Development
            ),
        ]
    );
}

#[derive(Debug, PartialEq, serde::Deserialize)]
struct Factory {
    factory: Entry,
}

#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    entry: bool,
}

fn a_gate_stating_its_metadata(seeding: &mut Seeding) -> Fixture {
    Fixture::new().package(
        "",
        &package_with(
            seeding,
            "gate",
            "[package.metadata.factory]\nentry = true\n",
        ),
    )
}

#[test]
fn a_members_metadata_reads_as_the_table_its_reader_names() {
    let fixture = a_gate_stating_its_metadata(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    let metadata = workspace
        .member(&named("gate"))
        .expect("the gate")
        .metadata::<Factory>()
        .expect("it reads");

    assert_eq!(
        metadata,
        Some(Factory {
            factory: Entry { entry: true }
        })
    );
}

#[test]
fn a_member_declaring_no_metadata_answers_none() {
    let fixture = a_lone_package(&mut seeding::seeding!(), "gate");
    let workspace = fixture.workspace();

    let metadata = workspace
        .member(&named("gate"))
        .expect("the gate")
        .metadata::<Factory>()
        .expect("it reads");

    assert_eq!(metadata, None);
}

fn a_gate_stating_metadata_its_reader_does_not_know(seeding: &mut Seeding) -> Fixture {
    Fixture::new().package(
        "",
        &package_with(
            seeding,
            "gate",
            "[package.metadata.factory]\nentry = true\nextra = 1\n",
        ),
    )
}

#[test]
fn metadata_that_does_not_read_as_its_table_is_refused_naming_the_member() {
    let fixture = a_gate_stating_metadata_its_reader_does_not_know(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    let refused = workspace
        .member(&named("gate"))
        .expect("the gate")
        .metadata::<Factory>()
        .expect_err("an unknown field refuses");

    assert_eq!(refused.member, named("gate"));
}

fn a_manifest_that_is_not_toml() -> Fixture {
    Fixture::new().holding("Cargo.toml", "[package\n")
}

#[test]
fn a_manifest_that_is_not_toml_is_unparsable() {
    assert!(a_manifest_that_is_not_toml().refused_as_unparsable());
}

fn a_listed_member_holding_no_manifest() -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/gate\"]\n")
        .holding("tools/gate/src/lib.rs", "")
}

#[test]
fn a_listed_member_holding_no_manifest_is_unreadable() {
    let fixture = a_listed_member_holding_no_manifest();

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::ManifestUnreadable { manifest, .. }) if manifest == "tools/gate/Cargo.toml"
    ));
}

fn a_gate_locked_without_its_entry(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .package("", &package(seeding, "gate"))
        .holding(
            "Cargo.lock",
            &locked(seeding, &[("other", "0.1.0", false, &[])]),
        )
}

fn a_lock_that_does_not_parse(seeding: &mut Seeding) -> Fixture {
    a_lone_package(seeding, "gate").holding("Cargo.lock", "version = 4\n[[package]]\nname = 7\n")
}

#[test]
fn a_lock_that_does_not_parse_is_refused_by_the_lock_alone() {
    let fixture = a_lock_that_does_not_parse(&mut seeding::seeding!());
    let workspace = fixture.workspace();

    assert!(matches!(
        workspace.locked(),
        Err(LockRefusal::Unparsable { lock, .. }) if lock == "Cargo.lock"
    ));
}

#[test]
fn a_lock_holding_no_entry_for_a_member_is_refused_naming_it() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_locked_without_its_entry(&mut seeding);
    let workspace = fixture.workspace();

    assert!(matches!(
        workspace.locked(),
        Err(LockRefusal::EntryNotUnique { member, entries: 0, .. }) if member == named("gate")
    ));
}

#[test]
fn a_workspace_whose_lock_lacks_a_members_entry_still_lists_the_member() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_locked_without_its_entry(&mut seeding);

    let workspace = fixture.loaded().expect("the lock is not read at load");

    assert!(workspace.member(&named("gate")).is_some());
}

fn a_gate_naming_the_dependency(seeding: &mut Seeding, dependency: &str) -> Fixture {
    Fixture::new()
        .package("", &package(seeding, "gate"))
        .holding(
            "Cargo.lock",
            &locked(
                seeding,
                &[
                    ("gate", "0.1.0", false, &[dependency]),
                    ("itoa", "1.0.15", true, &[]),
                ],
            ),
        )
}

#[test]
fn a_lock_naming_a_dependency_it_holds_no_entry_for_is_refused_naming_both() {
    let mut seeding = seeding::seeding!();
    for dependency in ["ghost", "ghost 1.0.0", "itoa 1.0.14"] {
        let fixture = a_gate_naming_the_dependency(&mut seeding, dependency);
        let workspace = fixture.workspace();

        let refusal = workspace.locked().err().expect("the lock is refused");

        assert_eq!(
            refusal.to_string(),
            format!(
                "Cargo.lock names {dependency} among the dependencies of gate, and holds no \
                 entry for it"
            )
        );
    }
}

#[test]
fn a_lock_naming_a_dependency_with_or_without_the_version_it_holds_is_read() {
    let mut seeding = seeding::seeding!();
    for dependency in ["itoa", "itoa 1.0.15"] {
        let fixture = a_gate_naming_the_dependency(&mut seeding, dependency);

        assert!(fixture.workspace().locked().is_ok(), "{dependency}");
    }
}

fn edition_refused(fixture: &Fixture, manifest: &str, stated: Option<&str>) -> bool {
    matches!(
        fixture.loaded(),
        Err(LoadRefusal::EditionUnsupported { manifest: refused, stated: edition })
            if refused == manifest && edition.as_deref() == stated
    )
}

fn a_package_stating_the_edition(edition: &str) -> Fixture {
    Fixture::new().package(
        "",
        &format!("[package]\nname = \"gate\"\nedition = \"{edition}\"\n"),
    )
}

#[test]
fn a_package_stating_another_edition_is_refused() {
    let fixture = a_package_stating_the_edition("2021");

    assert!(edition_refused(&fixture, "Cargo.toml", Some("2021")));
}

#[test]
fn a_package_stating_an_edition_cargo_does_not_know_is_refused_as_unsupported() {
    let fixture = a_package_stating_the_edition("2077");

    assert!(edition_refused(&fixture, "Cargo.toml", Some("2077")));
}

#[test]
fn a_package_of_another_edition_spelling_a_table_with_an_underscore_is_refused_as_unsupported() {
    let fixture = Fixture::new().package(
        "",
        "[package]\nname = \"gate\"\nedition = \"2021\"\n\n[dev_dependencies]\n",
    );

    assert!(edition_refused(&fixture, "Cargo.toml", Some("2021")));
}

#[test]
fn a_package_stating_no_edition_is_refused() {
    let fixture = Fixture::new().package("", "[package]\nname = \"gate\"\n");

    assert!(edition_refused(&fixture, "Cargo.toml", None));
}

fn a_package_inheriting_the_edition(edition: &str) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"tools/*\"]\n\n[workspace.package]\nedition = \"{edition}\"\n"
            ),
        )
        .package(
            "tools/gate",
            "[package]\nname = \"gate\"\nedition.workspace = true\n",
        )
}

#[test]
fn a_package_inheriting_another_edition_is_refused() {
    let fixture = a_package_inheriting_the_edition("2021");

    assert!(edition_refused(
        &fixture,
        "tools/gate/Cargo.toml",
        Some("2021")
    ));
}

#[test]
fn a_package_inheriting_the_supported_edition_loads() {
    let fixture = a_package_inheriting_the_edition(EDITION);

    assert!(fixture.workspace().member(&named("gate")).is_some());
}

#[test]
fn a_package_inheriting_an_edition_cargo_does_not_know_is_refused_as_unsupported() {
    let fixture = a_package_inheriting_the_edition("2077");

    assert!(edition_refused(
        &fixture,
        "tools/gate/Cargo.toml",
        Some("2077")
    ));
}

#[test]
fn a_package_inheriting_another_edition_spelling_a_table_with_an_underscore_is_refused_as_unsupported()
 {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/*\"]\n\n[workspace.package]\nedition = \"2021\"\n",
        )
        .package(
            "tools/gate",
            "[package]\nname = \"gate\"\nedition.workspace = true\n\n[dev_dependencies]\n",
        );

    assert!(edition_refused(
        &fixture,
        "tools/gate/Cargo.toml",
        Some("2021")
    ));
}

fn an_outside_package_inheriting_from_a_workspace_of_another_edition(_: &mut Seeding) -> Fixture {
    Fixture::new()
        .package(
            "",
            &format!(
                "[package]\nname = \"gate\"\nedition = \"{EDITION}\"\n\n[workspace]\nexclude = [\"suite\"]\n\n[dependencies]\ninner = {{ path = \"suite/inner\" }}\n"
            ),
        )
        .package(
            "suite",
            &format!(
                "[package]\nname = \"suite\"\nedition = \"2021\"\n\n[workspace]\nmembers = [\"inner\"]\n\n[workspace.package]\nedition = \"{EDITION}\"\n"
            ),
        )
        .package(
            "suite/inner",
            "[package]\nname = \"inner\"\nedition.workspace = true\n",
        )
}

#[test]
fn an_outside_package_inheriting_from_a_workspace_whose_own_package_is_of_another_edition_loads() {
    let fixture =
        an_outside_package_inheriting_from_a_workspace_of_another_edition(&mut seeding::seeding!());

    assert_eq!(directories_the_gate_builds_on(&fixture), ["suite/inner"]);
}

#[test]
fn an_outside_package_stating_another_edition_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"gate\"]\nexclude = [\"vendored\"]\n",
        )
        .package(
            "gate",
            &package_with(
                &mut seeding,
                "gate",
                "\n[dependencies]\nouter = { path = \"../vendored/outer\" }\n",
            ),
        )
        .package(
            "vendored/outer",
            "[package]\nname = \"outer\"\nedition = \"2018\"\n",
        );

    assert!(edition_refused(
        &fixture,
        "vendored/outer/Cargo.toml",
        Some("2018")
    ));
}

fn a_gate_beneath_a_bare_workspace(seeding: &mut Seeding, rest: &str) -> Fixture {
    Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package("tools/gate", &package_with(seeding, "gate", rest))
}

fn a_dependency_inheriting_a_key_the_workspace_does_not_hold(seeding: &mut Seeding) -> Fixture {
    a_gate_beneath_a_bare_workspace(seeding, "[dependencies]\nserde.workspace = true\n")
}

#[test]
fn inheriting_a_key_the_workspace_does_not_hold_refuses_the_whole_load() {
    let fixture =
        a_dependency_inheriting_a_key_the_workspace_does_not_hold(&mut seeding::seeding!());

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::InheritsUnheld { member, key, .. })
            if member == named("gate") && key == "workspace.dependencies.serde"
    ));
}

fn a_platform_dependency_inheriting_a_key_the_workspace_does_not_hold(
    seeding: &mut Seeding,
) -> Fixture {
    a_gate_beneath_a_bare_workspace(
        seeding,
        "\n[target.'cfg(windows)'.dependencies]\nwindows.workspace = true\n",
    )
}

#[test]
fn a_platform_dependency_inheriting_a_key_the_workspace_does_not_hold_refuses_the_load() {
    let fixture = a_platform_dependency_inheriting_a_key_the_workspace_does_not_hold(
        &mut seeding::seeding!(),
    );

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::InheritsUnheld { member, key, .. })
            if member == named("gate") && key == "workspace.dependencies.windows"
    ));
}

fn a_gate_inheriting_lints_the_workspace_does_not_hold(seeding: &mut Seeding) -> Fixture {
    a_gate_beneath_a_bare_workspace(seeding, "[lints]\nworkspace = true\n")
}

#[test]
fn inheriting_lints_the_workspace_does_not_hold_refuses_the_whole_load() {
    let fixture = a_gate_inheriting_lints_the_workspace_does_not_hold(&mut seeding::seeding!());

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::InheritsUnheld { member, key, .. })
            if member == named("gate") && key == "workspace.lints"
    ));
}

#[test]
fn a_path_dependency_on_a_directory_holding_no_manifest_is_missing() {
    let fixture = a_path_dependency_on_a_directory_holding_no_manifest(&mut seeding::seeding!());

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::DependencyMissing { dependency, directory, .. })
            if dependency == "shared" && directory.as_str() == "tools/shared"
    ));
}

#[test]
fn a_path_climbing_out_of_the_root_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new().package(
        "",
        &format!(
            "{}[dependencies]\nshared = {{ path = \"../shared\" }}\n",
            package(&mut seeding, "gate")
        ),
    );

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::PathClimbsOut { path, .. }) if path == "../shared"
    ));
}

fn a_binary_named_for_a_directory_cargo_builds_into(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .package(
            "",
            &format!(
                "{}[[bin]]\nname = \"deps\"\npath = \"src/main.rs\"\n",
                package(seeding, "gate")
            ),
        )
        .holding("src/main.rs", "fn main() {}")
}

#[test]
fn a_binary_named_for_a_directory_cargo_builds_into_is_unparsable() {
    let fixture = a_binary_named_for_a_directory_cargo_builds_into(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

struct WithAnUndecodableEntry {
    disk: Disk,
    beneath: MemberDirectory,
    crate_directory: bool,
}

impl Files for WithAnUndecodableEntry {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Fault> {
        self.disk.read(path)
    }

    fn entries_in(&self, directory: &MemberDirectory) -> Result<Option<Listing>, Fault> {
        let mut listing = self.disk.entries_in(directory)?;
        if directory == &self.beneath
            && let Some(listing) = listing.as_mut()
        {
            listing.undecodable.push(Undecodable {
                lossy: "gat\u{fffd}e".to_owned(),
                crate_directory: self.crate_directory,
            });
        }
        Ok(listing)
    }
}

fn loaded_with_an_undecodable_entry(
    fixture: &Fixture,
    beneath: &str,
    crate_directory: bool,
) -> Result<Vec<Member>, LoadRefusal> {
    let files = WithAnUndecodableEntry {
        disk: Disk::under(fixture.path()),
        beneath: MemberDirectory::root()
            .joined(beneath)
            .expect("inside the root"),
        crate_directory,
    };
    load(&files).map(|loaded| loaded.members)
}

#[test]
fn a_crate_directory_a_member_glob_walks_whose_name_does_not_decode_is_unreadable() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package("tools/ledger", &package(&mut seeding, "ledger"));

    assert!(matches!(
        loaded_with_an_undecodable_entry(&fixture, "tools", true),
        Err(LoadRefusal::ManifestUnreadable { fault: Fault::NotUtf8, manifest })
            if manifest == "tools/gat\u{fffd}e/Cargo.toml"
    ));
}

#[test]
fn a_file_a_member_glob_walks_whose_name_does_not_decode_is_passed_over() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/*\"]\n")
        .package("tools/ledger", &package(&mut seeding, "ledger"));

    assert_eq!(
        loaded_with_an_undecodable_entry(&fixture, "tools", false)
            .expect("the workspace loads")
            .iter()
            .map(|member| member.name().to_string())
            .collect::<Vec<_>>(),
        ["ledger"]
    );
}

fn targets_whose_files_lie_outside_the_root(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding("ws/Cargo.toml", "[workspace]\nmembers = [\"gate\"]\n")
        .package(
            "ws/gate",
            &format!(
                "{}build = \"../../shared/build.rs\"\n\n[lib]\npath = \"../../shared/lib.rs\"\n",
                package(seeding, "gate")
            ),
        )
        .holding("shared/lib.rs", "")
        .holding("shared/build.rs", "fn main() {}")
        .rooted_at("ws")
}

#[test]
fn a_target_whose_file_lies_outside_the_root_is_held_as_outside() {
    let fixture = targets_whose_files_lie_outside_the_root(&mut seeding::seeding!());

    let workspace = fixture.workspace();

    let gate = workspace.member(&named("gate")).expect("the gate");
    assert_eq!(
        gate.targets()
            .iter()
            .map(|target| target.source().clone())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([
            TargetSource::Outside(PathBuf::from("../shared/lib.rs")),
            TargetSource::Outside(PathBuf::from("../shared/build.rs")),
        ])
    );
}

fn a_gate_spelling(seeding: &mut Seeding, rest: &str) -> Fixture {
    let gate = package_with(seeding, "gate", rest);
    Fixture::new()
        .package("", &gate)
        .package("shared", &package(seeding, "shared"))
        .package("fixtures", &package(seeding, "fixtures"))
}

fn a_build_dependency_table_spelled_with_an_underscore(seeding: &mut Seeding) -> Fixture {
    a_gate_spelling(
        seeding,
        "\n[build_dependencies]\nshared = { path = \"shared\" }\n",
    )
}

#[test]
fn a_dependency_table_spelled_with_an_underscore_is_refused() {
    let fixture = a_build_dependency_table_spelled_with_an_underscore(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_platform_table_spelled_with_an_underscore(seeding: &mut Seeding) -> Fixture {
    a_gate_spelling(
        seeding,
        "\n[target.'cfg(unix)'.dev_dependencies]\nfixtures = { path = \"fixtures\" }\n",
    )
}

#[test]
fn a_platform_dependency_table_spelled_with_an_underscore_is_refused() {
    let fixture = a_platform_table_spelled_with_an_underscore(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_dependency_table_spelled_both_ways(seeding: &mut Seeding) -> Fixture {
    a_gate_spelling(
        seeding,
        "\n[dev-dependencies]\nfixtures = { path = \"fixtures\" }\n\n\
         [dev_dependencies]\nshared = { path = \"shared\" }\n",
    )
}

#[test]
fn a_dependency_table_spelled_both_ways_is_refused() {
    let fixture = a_dependency_table_spelled_both_ways(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_library_crate_type_spelled_with_an_underscore(seeding: &mut Seeding) -> Fixture {
    a_gate_spelling(seeding, "\n[lib]\ncrate_type = [\"rlib\", \"cdylib\"]\n")
}

#[test]
fn a_library_crate_type_spelled_with_an_underscore_is_refused() {
    let fixture = a_library_crate_type_spelled_with_an_underscore(&mut seeding::seeding!());

    assert!(fixture.refused_as_unparsable());
}

fn a_path_dependency_beneath_a_listed_member_an_exclusion_holds(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"vendor/gate\"]\nexclude = [\"vendor\"]\n",
        )
        .package(
            "vendor/gate",
            &format!(
                "{}[dependencies]\nmacros = {{ path = \"macros\" }}\n",
                package(seeding, "gate")
            ),
        )
        .package("vendor/gate/macros", &package(seeding, "macros"))
        .package("vendor/other", &package(seeding, "other"))
}

#[test]
fn a_path_dependency_beneath_a_listed_member_is_a_member_though_an_exclusion_holds_it() {
    let fixture =
        a_path_dependency_beneath_a_listed_member_an_exclusion_holds(&mut seeding::seeding!());

    assert_eq!(
        fixture.member_directories(),
        ["vendor/gate", "vendor/gate/macros"]
    );
}

fn a_path_dependency_an_exclusion_holds_beneath_a_glob(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"vendor/*\"]\nexclude = [\"vendor/parked\"]\n",
        )
        .package(
            "vendor/gate",
            &format!(
                "{}[dependencies]\nparked = {{ path = \"../parked\" }}\n",
                package(seeding, "gate")
            ),
        )
        .package("vendor/parked", &package(seeding, "parked"))
}

#[test]
fn a_path_dependency_an_exclusion_holds_stays_outside_though_a_glob_lists_its_parent() {
    let fixture = a_path_dependency_an_exclusion_holds_beneath_a_glob(&mut seeding::seeding!());

    assert_eq!(fixture.member_directories(), ["vendor/gate"]);
}

fn a_root_excluding_itself(seeding: &mut Seeding) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"tools/*\"]\nexclude = [\".\"]\n",
        )
        .package("tools/gate", &package(seeding, "gate"))
}

#[test]
fn excluding_the_root_itself_leaves_out_every_directory_a_glob_lists() {
    let fixture = a_root_excluding_itself(&mut seeding::seeding!());

    assert_eq!(fixture.workspace().members().count(), 0);
}

fn a_gate_reaching_a_vendored_package_whose_dev_dependency_is(
    seeding: &mut Seeding,
    path: &str,
) -> Fixture {
    Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"gate\"]\nexclude = [\"vendored\"]\n",
        )
        .package(
            "gate",
            &format!(
                "{}\n[dependencies]\nouter = {{ path = \"../vendored/outer\" }}\n",
                package(seeding, "gate")
            ),
        )
        .package(
            "vendored/outer",
            &format!(
                "{}\n[dev-dependencies]\nfixtures = {{ path = \"{path}\" }}\n",
                package(seeding, "outer")
            ),
        )
}

fn a_vendored_package_whose_dev_dependency_is_absent(seeding: &mut Seeding) -> Fixture {
    a_gate_reaching_a_vendored_package_whose_dev_dependency_is(seeding, "../absent")
}

fn a_vendored_package_whose_dev_dependency_climbs_out(seeding: &mut Seeding) -> Fixture {
    a_gate_reaching_a_vendored_package_whose_dev_dependency_is(seeding, "../../../beyond")
}

#[test]
fn a_vendored_package_whose_dev_dependency_is_absent_loads_as_cargo_builds_it() {
    let fixture = a_vendored_package_whose_dev_dependency_is_absent(&mut seeding::seeding!());

    assert_eq!(directories_the_gate_builds_on(&fixture), ["vendored/outer"]);
}

#[test]
fn a_vendored_package_whose_dev_dependency_climbs_out_loads_as_cargo_builds_it() {
    let fixture = a_vendored_package_whose_dev_dependency_climbs_out(&mut seeding::seeding!());

    assert_eq!(directories_the_gate_builds_on(&fixture), ["vendored/outer"]);
}

fn a_gate_reaching_a_nested_package_inheriting(
    seeding: &mut Seeding,
    nested_workspace: Option<&str>,
) -> Fixture {
    let fixture = Fixture::new()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"gate\"]\nexclude = [\"nested\"]\n",
        )
        .package(
            "gate",
            &format!(
                "{}\n[dependencies]\na = {{ path = \"../nested/crates/a\" }}\n",
                package(seeding, "gate")
            ),
        )
        .package(
            "nested/crates/a",
            &format!(
                "{}\n[dependencies]\nb.workspace = true\n",
                package(seeding, "a")
            ),
        )
        .package("nested/crates/b", &package(seeding, "b"));
    match nested_workspace {
        Some(manifest) => fixture.holding("nested/Cargo.toml", manifest),
        None => fixture,
    }
}

fn a_gate_reaching_a_package_inheriting_from_a_nested_workspace(seeding: &mut Seeding) -> Fixture {
    a_gate_reaching_a_nested_package_inheriting(
        seeding,
        Some(
            "[workspace]\nmembers = [\"crates/a\"]\n\n\
         [workspace.dependencies]\nb = { path = \"crates/b\" }\n",
        ),
    )
}

#[test]
fn a_closure_reaches_what_an_outside_package_inherits_from_its_own_workspace() {
    let fixture =
        a_gate_reaching_a_package_inheriting_from_a_nested_workspace(&mut seeding::seeding!());

    assert_eq!(
        directories_the_gate_builds_on(&fixture),
        ["nested/crates/a", "nested/crates/b"]
    );
}

#[test]
fn an_outside_package_inheriting_from_no_workspace_is_refused() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_reaching_a_nested_package_inheriting(&mut seeding, None);

    let refusal = fixture
        .loaded()
        .expect_err("cargo finds no workspace root for it");

    assert!(
        matches!(refusal, LoadRefusal::InheritsUnheld { ref key, .. } if key == "workspace.dependencies.b"),
        "{refusal}"
    );
}

#[test]
fn an_outside_package_its_own_workspace_excludes_inherits_from_none() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_reaching_a_nested_package_inheriting(
        &mut seeding,
        Some(
            "[workspace]\nexclude = [\"crates/a\"]\n\n\
         [workspace.dependencies]\nb = { path = \"crates/b\" }\n",
        ),
    );

    let refusal = fixture
        .loaded()
        .expect_err("cargo finds no workspace root for it");

    assert!(
        matches!(refusal, LoadRefusal::InheritsUnheld { ref key, .. } if key == "workspace.dependencies.b"),
        "{refusal}"
    );
}

#[test]
fn an_outside_package_naming_its_workspace_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = a_gate_reaching_a_nested_package_inheriting(&mut seeding, None).holding(
        "nested/crates/a/Cargo.toml",
        &package_with(&mut seeding, "a", "workspace = \"../../elsewhere\"\n"),
    );

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::LayoutUnsupported { manifest, layout: UnsupportedLayout::NamedWorkspace })
            if manifest == "nested/crates/a/Cargo.toml"
    ));
}

#[test]
fn a_member_naming_its_workspace_is_refused_as_an_unsupported_layout() {
    let mut seeding = seeding::seeding!();
    let fixture = Fixture::new()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"tools/gate\"]\n")
        .package(
            "tools/gate",
            &package_with(&mut seeding, "gate", "workspace = \"../..\"\n"),
        );

    assert!(matches!(
        fixture.loaded(),
        Err(LoadRefusal::LayoutUnsupported { manifest, layout: UnsupportedLayout::NamedWorkspace })
            if manifest == "tools/gate/Cargo.toml"
    ));
}
