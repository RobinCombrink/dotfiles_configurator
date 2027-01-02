use std::cell::Cell;

use proptest::prelude::*;

use super::*;
use crate::seeders::{Committed, Lost, named, unreadable};

const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";
const SHARED: &str = "https://example.invalid/shared.git";

fn commit(digit: char) -> Commit {
    Commit::try_from(digit.to_string().repeat(40)).expect("a full commit")
}

fn manifest(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{rest}")
}

fn entry(name: &str, version: &str, source: &str, dependencies: &[&str]) -> String {
    let source = match source {
        "" => String::new(),
        source => format!("source = \"{source}\"\n"),
    };
    let dependencies: String = dependencies
        .iter()
        .map(|dependency| format!(" \"{dependency}\",\n"))
        .collect();
    format!(
        "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n{source}dependencies = [\n{dependencies}]\n"
    )
}

type Fetched = BTreeMap<Commit, Committed>;

fn read_from(fetched: &Fetched) -> impl Fn(&Commit) -> Loaded<Unreadable> {
    |commit| match fetched.get(commit) {
        Some(files) => Workspace::unless_refused(files),
        None => Ok(None),
    }
}

#[track_caller]
fn fingerprint_through<E, Read: Fn(&Commit) -> Loaded<E>>(
    workspace: &Committed,
    member: &str,
    pinned: &PinnedRepositories<Read, E>,
) -> Fingerprint {
    let workspace = workspace.workspace();
    let locked = workspace.locked().expect("the lock reads").expect("a lock");
    locked.fingerprint_of(
        workspace.member(&named(member)).expect("the member"),
        pinned,
    )
}

#[track_caller]
fn fingerprint_reading(workspace: &Committed, member: &str, fetched: &Fetched) -> Fingerprint {
    fingerprint_through(
        workspace,
        member,
        &PinnedRepositories::read_by(read_from(fetched)),
    )
}

#[track_caller]
fn fingerprint(workspace: &Committed, member: &str) -> Fingerprint {
    fingerprint_reading(workspace, member, &Fetched::new())
}

fn locking(left_pad: &str, pad_check: &str) -> String {
    [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &["left-pad", "pad-check"]),
        entry("left-pad", left_pad, REGISTRY, &[]),
        entry("pad-check", pad_check, REGISTRY, &[]),
    ]
    .concat()
}

fn a_member_with_a_test_dependency() -> Committed {
    Committed::default()
        .holding("Cargo.toml", "[workspace]\nmembers = [\"alpha\"]\n")
        .holding(
            "alpha/Cargo.toml",
            &manifest(
                "alpha",
                "[dependencies]\nleft-pad = \"1\"\n[dev-dependencies]\npad-check = \"1\"\n",
            ),
        )
        .holding("alpha/src/main.rs", "fn main() {}\n")
        .holding("Cargo.lock", &locking("1.0.0", "1.0.0"))
}

#[test]
fn a_version_only_tests_use_leaves_the_fingerprint_equal_and_one_a_build_uses_does_not() {
    let before = a_member_with_a_test_dependency();
    let tested = before
        .clone()
        .holding("Cargo.lock", &locking("1.0.0", "1.0.1"));
    let built = before
        .clone()
        .holding("Cargo.lock", &locking("1.0.1", "1.0.1"));

    let [before, tested, built] =
        [before, tested, built].map(|workspace| fingerprint(&workspace, "alpha"));

    assert_eq!(before, tested);
    assert_eq!(
        built
            .difference_from(&tested)
            .map(|difference| difference.to_string()),
        Some("its dependencies have changed".to_owned())
    );
}

#[test]
fn a_members_own_change_is_a_difference_in_content_alone() {
    let before = a_member_with_a_test_dependency();
    let after = before
        .clone()
        .holding("alpha/src/main.rs", "fn main() { std::process::abort() }\n");

    let [before, after] = [before, after].map(|workspace| fingerprint(&workspace, "alpha"));

    assert_eq!(
        after.difference_from(&before),
        Some(FingerprintDifference::Content)
    );
}

fn two_members(rest: &str) -> String {
    format!("[workspace]\nresolver = \"2\"\nmembers = [\"alpha\", \"beta\"]\n{rest}")
}

fn alpha_beside_beta(dependency_sections: &str) -> Committed {
    let lock = [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &[]),
        entry("beta", "0.1.0", "", &[]),
    ]
    .concat();
    Committed::default()
        .holding("Cargo.toml", &two_members(""))
        .holding("alpha/Cargo.toml", &manifest("alpha", dependency_sections))
        .holding("alpha/src/main.rs", "fn main() {}\n")
        .holding("beta/Cargo.toml", &manifest("beta", ""))
        .holding("beta/src/lib.rs", "pub fn beta() {}\n")
        .holding("Cargo.lock", &lock)
}

fn drift_of(
    member: &str,
    before: &Committed,
    path: &str,
    content: &str,
) -> Option<FingerprintDifference> {
    let after = before.clone().holding(path, content);
    fingerprint(&after, member).difference_from(&fingerprint(before, member))
}

fn drift_of_alpha_once_beta_changes(before: &Committed) -> Option<FingerprintDifference> {
    drift_of("alpha", before, "beta/src/lib.rs", "pub fn changed() {}\n")
}

#[test]
fn a_file_the_member_is_not_built_from_leaves_the_fingerprint_equal() {
    let before = alpha_beside_beta("");

    assert_eq!(
        ["README.md", "beta/src/lib.rs"].map(|path| drift_of("alpha", &before, path, "changed\n")),
        [None, None]
    );
}

#[test]
fn a_change_to_a_crate_a_member_builds_on_by_path_is_a_difference_in_dependencies() {
    let depending = [
        "[dependencies]\nbeta = { path = \"../beta\" }\n",
        "[target.'cfg(windows)'.dependencies]\nbeta = { path = \"../beta\" }\n",
        "[build-dependencies]\nbeta = { path = \"../beta\" }\n",
    ];

    assert_eq!(
        depending.map(|sections| drift_of_alpha_once_beta_changes(&alpha_beside_beta(sections))),
        [Some(FingerprintDifference::Dependencies); 3]
    );
}

#[test]
fn a_change_to_a_crate_only_a_members_tests_build_on_leaves_the_fingerprint_equal() {
    let before = alpha_beside_beta("[dev-dependencies]\nbeta = { path = \"../beta\" }\n");

    assert_eq!(drift_of_alpha_once_beta_changes(&before), None);
}

#[test]
fn a_change_to_a_crate_inherited_from_the_workspace_dependencies_is_part_of_the_fingerprint() {
    let before = alpha_beside_beta("[dependencies]\nbeta = { workspace = true }\n").holding(
        "Cargo.toml",
        &two_members("[workspace.dependencies]\nbeta = { path = \"beta\" }\n"),
    );

    assert_eq!(
        drift_of_alpha_once_beta_changes(&before),
        Some(FingerprintDifference::Dependencies)
    );
}

#[test]
fn a_change_to_a_crate_its_dependency_builds_on_is_part_of_the_fingerprint() {
    let lock = [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &["gamma"]),
        entry("beta", "0.1.0", "", &[]),
        entry("gamma", "0.1.0", "", &["beta"]),
    ]
    .concat();
    let before = alpha_beside_beta("[dependencies]\ngamma = { path = \"../gamma\" }\n")
        .holding(
            "gamma/Cargo.toml",
            &manifest("gamma", "[dependencies]\nbeta = { path = \"../beta\" }\n"),
        )
        .holding("gamma/src/lib.rs", "pub fn gamma() {}\n")
        .holding("Cargo.lock", &lock);

    assert_eq!(
        drift_of_alpha_once_beta_changes(&before),
        Some(FingerprintDifference::Dependencies)
    );
}

fn drift_of_alpha_once_what_beta_inherits_moves(
    dependency_sections: &str,
) -> Option<FingerprintDifference> {
    let root = |requirement: &str| {
        two_members(&format!(
            "[workspace.dependencies]\nleft-pad = \"{requirement}\"\n"
        ))
    };
    let before = alpha_beside_beta(dependency_sections)
        .holding("Cargo.toml", &root("1.3.0"))
        .holding(
            "beta/Cargo.toml",
            &manifest("beta", "[dependencies]\nleft-pad = { workspace = true }\n"),
        );
    drift_of("alpha", &before, "Cargo.toml", &root("1.4.0"))
}

#[test]
fn a_requirement_only_another_member_inherits_leaves_the_fingerprint_equal() {
    assert_eq!(drift_of_alpha_once_what_beta_inherits_moves(""), None);
}

#[test]
fn what_a_crate_it_builds_on_by_path_inherits_is_part_of_the_fingerprint() {
    assert_eq!(
        drift_of_alpha_once_what_beta_inherits_moves(
            "[dependencies]\nbeta = { path = \"../beta\" }\n"
        ),
        Some(FingerprintDifference::Dependencies)
    );
}

#[test]
fn a_member_added_to_the_workspace_leaves_every_other_fingerprint_equal() {
    let before = alpha_beside_beta("");
    let lock = [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &[]),
        entry("beta", "0.1.0", "", &[]),
        entry("epsilon", "0.1.0", "", &[]),
    ]
    .concat();
    let after = before
        .clone()
        .holding(
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"alpha\", \"beta\", \"epsilon\"]\n",
        )
        .holding("epsilon/Cargo.toml", &manifest("epsilon", ""))
        .holding("epsilon/src/main.rs", "fn main() {}\n")
        .holding("Cargo.lock", &lock);

    assert_eq!(
        ["alpha", "beta"].map(|member| {
            fingerprint(&after, member).difference_from(&fingerprint(&before, member))
        }),
        [None, None]
    );
}

#[test]
fn a_release_profile_is_part_of_every_members_fingerprint() {
    let before = alpha_beside_beta("");

    assert_eq!(
        ["alpha", "beta"].map(|member| {
            drift_of(
                member,
                &before,
                "Cargo.toml",
                &two_members("[profile.release]\nlto = true\n"),
            )
        }),
        [Some(FingerprintDifference::Dependencies); 2]
    );
}

#[test]
fn a_version_locked_several_levels_beneath_a_member_is_part_of_its_fingerprint() {
    let locked_on = |pad_bytes: &str| {
        [
            "version = 4\n".to_owned(),
            entry("alpha", "0.1.0", "", &["left-pad"]),
            entry("beta", "0.1.0", "", &[]),
            entry("left-pad", "1.3.0", REGISTRY, &["pad-core"]),
            entry("pad-core", "1.0.0", REGISTRY, &["pad-bytes"]),
            entry("pad-bytes", pad_bytes, REGISTRY, &[]),
        ]
        .concat()
    };
    let before = alpha_beside_beta("[dependencies]\nleft-pad = \"1\"\n")
        .holding("Cargo.lock", &locked_on("1.0.0"));

    assert_eq!(
        drift_of("alpha", &before, "Cargo.lock", &locked_on("1.0.1")),
        Some(FingerprintDifference::Dependencies)
    );
}

fn drifts_once_the_shared_requirement_moves(inheriting: &str) -> Option<FingerprintDifference> {
    let root = |requirement: &str| {
        format!(
            "[workspace]\nmembers = [\"alpha\"]\n[workspace.dependencies]\n\
             left-pad = \"{requirement}\"\n"
        )
    };
    let before = Committed::default()
        .holding("Cargo.toml", &root("1"))
        .holding("alpha/Cargo.toml", &manifest("alpha", inheriting))
        .holding("alpha/src/main.rs", "fn main() {}\n")
        .holding("Cargo.lock", &locking("1.0.0", "1.0.0"));
    let after = before.clone().holding("Cargo.toml", &root("1.0"));

    let [before, after] = [before, after].map(|workspace| fingerprint(&workspace, "alpha"));
    after.difference_from(&before)
}

#[test]
fn a_requirement_only_tests_inherit_leaves_the_fingerprint_equal() {
    let inheriting = [
        "[dev-dependencies]\nleft-pad.workspace = true\n",
        "[target.'cfg(unix)'.dev-dependencies]\nleft-pad.workspace = true\n",
    ];

    assert_eq!(
        inheriting.map(drifts_once_the_shared_requirement_moves),
        [None, None]
    );
}

#[test]
fn a_requirement_a_build_inherits_is_part_of_the_fingerprint() {
    let inheriting = [
        "[dependencies]\nleft-pad.workspace = true\n",
        "[build-dependencies]\nleft-pad.workspace = true\n",
        "[target.'cfg(unix)'.dependencies]\nleft-pad.workspace = true\n",
        "[dependencies]\nleft-pad.workspace = true\n[dev-dependencies]\nleft-pad.workspace = true\n",
    ];

    assert_eq!(
        inheriting.map(drifts_once_the_shared_requirement_moves),
        [Some(FingerprintDifference::Dependencies); 4]
    );
}

fn vendored_workspace(requirement: &str) -> String {
    format!(
        "[workspace]\nmembers = [\"inner\"]\n[workspace.dependencies]\nitoa = \"{requirement}\"\n"
    )
}

fn a_member_reaching_an_outside_package() -> Committed {
    let lock = [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &["inner"]),
        entry("inner", "0.1.0", "", &["itoa"]),
        entry("itoa", "1.0.0", REGISTRY, &[]),
    ]
    .concat();
    Committed::default()
        .holding(
            "Cargo.toml",
            "[workspace]\nmembers = [\"alpha\"]\nexclude = [\"vendored\"]\n",
        )
        .holding(
            "alpha/Cargo.toml",
            &manifest(
                "alpha",
                "[dependencies]\ninner = { path = \"../vendored/inner\" }\n",
            ),
        )
        .holding("alpha/src/main.rs", "fn main() {}\n")
        .holding("vendored/Cargo.toml", &vendored_workspace("1"))
        .holding(
            "vendored/inner/Cargo.toml",
            &manifest("inner", "[dependencies]\nitoa.workspace = true\n"),
        )
        .holding("vendored/inner/src/lib.rs", "")
        .holding("Cargo.lock", &lock)
}

#[test]
fn what_a_package_outside_the_workspace_inherits_is_part_of_the_fingerprint() {
    let before = a_member_reaching_an_outside_package();
    let after = before
        .clone()
        .holding("vendored/Cargo.toml", &vendored_workspace("1.0"));

    let [before, after] = [before, after].map(|workspace| fingerprint(&workspace, "alpha"));

    assert_eq!(before.dependency_subtrees, after.dependency_subtrees);
    assert_eq!(
        after.difference_from(&before),
        Some(FingerprintDifference::Dependencies)
    );
}

fn shared_workspace(requirement: &str, rest: &str) -> String {
    format!(
        "[workspace]\nmembers = [\"clock\", \"instants\", \"seeding\"]\n\
         [workspace.dependencies]\nitoa = \"{requirement}\"\n{rest}"
    )
}

fn shared() -> Committed {
    Committed::default()
        .holding("Cargo.toml", &shared_workspace("1", ""))
        .holding(
            "clock/Cargo.toml",
            &manifest(
                "clock",
                "[dependencies]\ninstants = { path = \"../instants\" }\n",
            ),
        )
        .holding("clock/src/lib.rs", "pub fn now() {}\n")
        .holding(
            "instants/Cargo.toml",
            &manifest("instants", "[dependencies]\nitoa.workspace = true\n"),
        )
        .holding("instants/src/lib.rs", "pub fn instant() {}\n")
        .holding("seeding/Cargo.toml", &manifest("seeding", ""))
        .holding("seeding/src/lib.rs", "pub fn seed() {}\n")
}

fn pinning(pin: &Commit) -> Committed {
    let pinned = format!("{{ git = \"{SHARED}\", rev = \"{pin}\" }}");
    let source = format!("git+{SHARED}?rev={pin}#{pin}");
    let lock = [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &["clock"]),
        entry("clock", "0.1.0", &source, &["instants"]),
        entry("delta", "0.1.0", "", &["seeding"]),
        entry("instants", "0.1.0", &source, &[]),
        entry("seeding", "0.1.0", &source, &[]),
    ]
    .concat();
    Committed::default()
        .holding(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"alpha\", \"delta\"]\n[workspace.dependencies]\n\
                 clock = {pinned}\nseeding = {pinned}\n\
                 [patch.crates-io]\ninstants = {pinned}\n"
            ),
        )
        .holding(
            "alpha/Cargo.toml",
            &manifest("alpha", "[dependencies]\nclock.workspace = true\n"),
        )
        .holding("alpha/src/main.rs", "fn main() {}\n")
        .holding(
            "delta/Cargo.toml",
            &manifest("delta", "[dependencies]\nseeding.workspace = true\n"),
        )
        .holding("delta/src/main.rs", "fn main() {}\n")
        .holding("Cargo.lock", &lock)
}

fn moved_between(
    pins: [&Commit; 2],
    member: &str,
    fetched: &Fetched,
) -> Option<FingerprintDifference> {
    let [before, after] = pins.map(|pin| fingerprint_reading(&pinning(pin), member, fetched));
    after.difference_from(&before)
}

fn drifts_once_shared_holds(
    member: &str,
    path: &str,
    content: &str,
) -> Option<FingerprintDifference> {
    let (first, second) = (commit('1'), commit('2'));
    let fetched = Fetched::from([
        (first.clone(), shared()),
        (second.clone(), shared().holding(path, content)),
    ]);
    moved_between([&first, &second], member, &fetched)
}

#[test]
fn a_moved_pin_drifts_only_the_member_whose_shared_crate_changed() {
    let drifts = ["alpha", "delta"].map(|member| {
        drifts_once_shared_holds(member, "seeding/src/lib.rs", "pub fn seeded() {}\n")
    });

    assert_eq!(drifts, [None, Some(FingerprintDifference::Dependencies)]);
}

#[test]
fn a_moved_pin_drifts_a_member_whose_shared_crate_builds_on_one_that_changed() {
    assert_eq!(
        drifts_once_shared_holds("alpha", "instants/src/lib.rs", "pub fn moment() {}\n"),
        Some(FingerprintDifference::Dependencies)
    );
}

#[test]
fn what_cargo_ignores_in_a_pinned_repository_leaves_the_fingerprint_equal() {
    let ignored = [
        ("Cargo.lock", "version = 4\n".to_owned()),
        (
            "Cargo.toml",
            shared_workspace("1", "[profile.release]\nlto = true\n"),
        ),
        (
            "Cargo.toml",
            shared_workspace(
                "1",
                "[patch.crates-io]\nryu = { git = \"https://example.invalid/ryu.git\" }\n",
            ),
        ),
        (
            "Cargo.toml",
            shared_workspace(
                "1",
                "[replace]\n\"ryu:1.0.0\" = { git = \"https://example.invalid/ryu.git\" }\n",
            ),
        ),
        (
            "Cargo.toml",
            shared_workspace("1", "").replacen(
                "[workspace]\n",
                "[workspace]\nresolver = \"3\"\n",
                1,
            ),
        ),
    ];

    let drifts = ignored
        .each_ref()
        .map(|(path, content)| drifts_once_shared_holds("alpha", path, content));

    assert_eq!(drifts, [None; 5]);
}

fn a_member_taking_clock_at(direct: &Commit, through_delta: &Commit) -> Committed {
    let sourced = |pin: &Commit| format!("git+{SHARED}?rev={pin}#{pin}");
    let lock = [
        "version = 4\n".to_owned(),
        entry(
            "alpha",
            "0.1.0",
            "",
            &[&format!("clock 0.1.0 ({})", sourced(direct)), "delta"],
        ),
        entry("clock", "0.1.0", &sourced(direct), &[]),
        entry("clock", "0.1.0", &sourced(through_delta), &[]),
        entry(
            "delta",
            "0.1.0",
            "",
            &[&format!("clock 0.1.0 ({})", sourced(through_delta))],
        ),
    ]
    .concat();
    let taking = |pin: &Commit| format!("clock = {{ git = \"{SHARED}\", rev = \"{pin}\" }}\n");
    Committed::default()
        .holding(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"alpha\", \"delta\"]\n[workspace.dependencies]\n{}",
                taking(direct)
            ),
        )
        .holding(
            "alpha/Cargo.toml",
            &manifest(
                "alpha",
                "[dependencies]\nclock.workspace = true\ndelta = { path = \"../delta\" }\n",
            ),
        )
        .holding("alpha/src/main.rs", "fn main() {}\n")
        .holding(
            "delta/Cargo.toml",
            &manifest(
                "delta",
                &format!("[dependencies]\n{}", taking(through_delta)),
            ),
        )
        .holding("delta/src/lib.rs", "")
        .holding("Cargo.lock", &lock)
}

#[test]
fn a_package_pinned_twice_is_compared_by_its_contents_whichever_pin_sorts_first() {
    let [lowest, another, highest] = ['1', '2', '3'].map(commit);
    let fetched = Fetched::from([
        (lowest.clone(), shared()),
        (
            another.clone(),
            shared().holding("clock/src/lib.rs", "pub fn moment() {}\n"),
        ),
        (highest.clone(), shared()),
    ]);

    let [before, after] = [&lowest, &highest].map(|direct| {
        fingerprint_reading(
            &a_member_taking_clock_at(direct, &another),
            "alpha",
            &fetched,
        )
    });

    assert_eq!(before.pinned_packages.len(), 2);
    assert_eq!(after.difference_from(&before), None);
}

#[test]
fn a_changed_binding_in_a_pinned_repository_drifts_only_the_member_whose_crate_inherits_it() {
    let drifts = ["alpha", "delta"]
        .map(|member| drifts_once_shared_holds(member, "Cargo.toml", &shared_workspace("1.0", "")));

    assert_eq!(drifts, [Some(FingerprintDifference::Dependencies), None]);
}

#[test]
fn a_pin_no_repository_holds_is_compared_by_its_commit() {
    let (first, second) = (commit('1'), commit('2'));
    let none = Fetched::new();

    let moved = moved_between([&first, &second], "alpha", &none);
    let unmoved = moved_between([&first, &first], "alpha", &none);

    assert_eq!(moved, Some(FingerprintDifference::Dependencies));
    assert_eq!(unmoved, None);
}

fn built_from(fingerprint: Fingerprint) -> Vec<PinnedSource> {
    fingerprint
        .pinned_packages
        .into_iter()
        .map(|package| package.built_from)
        .collect()
}

#[test]
fn a_pinned_repository_that_does_not_load_is_compared_by_its_commit() {
    let pin = commit('1');
    let refused = shared().holding(
        "seeding/Cargo.toml",
        "[package]\nname = \"seeding\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );

    let alpha = fingerprint_reading(
        &pinning(&pin),
        "alpha",
        &Fetched::from([(pin.clone(), refused)]),
    );

    assert_eq!(
        built_from(alpha),
        [PinnedSource::Commit(pin.clone()), PinnedSource::Commit(pin)]
    );
}

#[test]
fn a_pinned_repository_that_does_not_read_is_compared_by_its_commit_and_its_fault_is_kept() {
    for lost in [Lost::Entries, Lost::Content("Cargo.toml")] {
        let pin = commit('1');
        let fetched = Fetched::from([(pin.clone(), shared().losing(lost))]);
        let pinned = PinnedRepositories::read_by(read_from(&fetched));

        let delta = fingerprint_through(&pinning(&pin), "delta", &pinned);

        let faults: Vec<(Commit, String)> = pinned
            .into_faults()
            .map(|(commit, fault)| (commit, fault.to_string()))
            .collect();
        assert_eq!(
            built_from(delta),
            [PinnedSource::Commit(pin.clone())],
            "{lost:?}"
        );
        assert_eq!(faults, [(pin, unreadable().to_string())], "{lost:?}");
    }
}

#[test]
fn a_repository_that_could_not_be_looked_for_is_a_fault_naming_the_commit_wanted() {
    let pin = commit('1');
    let pinned = PinnedRepositories::read_by(|_| Err("the shelf is locked"));

    fingerprint_through(&pinning(&pin), "delta", &pinned);

    assert_eq!(
        pinned.into_faults().collect::<Vec<_>>(),
        [(pin, "the shelf is locked")]
    );
}

#[test]
fn a_pin_no_repository_holds_or_whose_workspace_is_refused_is_no_fault() {
    let pin = commit('1');
    let refused = shared().holding("Cargo.toml", "[workspace\n");

    for fetched in [Fetched::new(), Fetched::from([(pin.clone(), refused)])] {
        let pinned = PinnedRepositories::read_by(read_from(&fetched));

        fingerprint_through(&pinning(&pin), "delta", &pinned);

        assert_eq!(pinned.into_faults().count(), 0);
    }
}

#[test]
fn a_pinned_repository_is_read_once_however_many_packages_it_holds() {
    let pin = commit('1');
    let fetched = Fetched::from([(pin.clone(), shared())]);
    let read = read_from(&fetched);
    let reads = Cell::new(0);
    let pinned = PinnedRepositories::read_by(|commit: &Commit| {
        reads.set(reads.get() + 1);
        read(commit)
    });

    let alpha = fingerprint_through(&pinning(&pin), "alpha", &pinned);

    assert_eq!(alpha.pinned_packages.len(), 2);
    assert_eq!(reads.get(), 1);
}

fn sourced(source: &str) -> LockedPackage {
    LockedPackage {
        name: named("clock"),
        version: semver::Version::new(0, 1, 0),
        source: Some(source.to_owned()),
        checksum: None,
        dependencies: Default::default(),
    }
}

proptest! {
    #[test]
    fn a_git_source_is_split_into_its_repository_and_its_commit(
        commit in "[0-9a-f]{40}",
        reference in proptest::option::of("(branch|tag|rev)=[a-z0-9]{1,8}"),
    ) {
        let query = reference.map(|reference| format!("?{reference}")).unwrap_or_default();

        let pin = pin_of(&sourced(&format!("git+{SHARED}{query}#{commit}")));

        prop_assert_eq!(
            pin,
            Some((
                format!("git+{SHARED}"),
                Commit::try_from(commit).expect("a full commit")
            ))
        );
    }
}

#[test]
fn a_source_that_names_no_full_git_commit_is_not_a_pin() {
    let sources = [
        REGISTRY.to_owned(),
        format!("git+{SHARED}"),
        format!("git+{SHARED}?rev=e549286#e549286"),
    ];

    assert_eq!(
        sources.map(|source| pin_of(&sourced(&source))),
        [None, None, None]
    );
}
