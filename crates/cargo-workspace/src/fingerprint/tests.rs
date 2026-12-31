use std::cell::Cell;
use std::path::Path;

use git_reading::Presence;
use git_seeding::{a_commit, a_repository, git};
use proptest::prelude::*;
use seeding::Seeding;
use tempfile::TempDir;

use super::*;
use crate::seeders::named;

const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";
const SHARED: &str = "https://example.invalid/shared.git";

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

fn committed(seeding: &mut Seeding, repository: &Path, files: &[(&str, &str)]) -> Commit {
    for (file, content) in files {
        let path = repository.join(file);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(path, content).expect("a file");
        git(repository, &["add", "--", file]);
    }
    a_commit(seeding).empty().made_in(repository)
}

fn read_from(repository: &Path) -> impl Fn(&Commit) -> Result<Option<Repository>, Unreadable> {
    |commit| {
        let repository = Repository::open(repository)?;
        let held = repository.presence(commit)? == Presence::Present;
        Ok(held.then_some(repository))
    }
}

fn no_repository(_: &Commit) -> Result<Option<Repository>, Unreadable> {
    Ok(None)
}

#[track_caller]
fn fingerprint_reading(
    workspace: &Path,
    commit: &Commit,
    member: &str,
    read: impl Fn(&Commit) -> Result<Option<Repository>, Unreadable>,
) -> Fingerprint {
    fingerprint_through(
        workspace,
        commit,
        member,
        &PinnedRepositories::read_by(read),
    )
}

#[track_caller]
fn fingerprint_through<E, Read: Fn(&Commit) -> Result<Option<Repository>, E>>(
    workspace: &Path,
    commit: &Commit,
    member: &str,
    pinned: &PinnedRepositories<Read, E>,
) -> Fingerprint {
    let repository = Repository::open(workspace).expect("the workspace opens");
    let tree = repository
        .tree(commit)
        .expect("the store reads")
        .expect("the commit is held");
    let workspace = Workspace::load(&tree).expect("the workspace loads");
    let locked = workspace.locked().expect("the lock reads").expect("a lock");
    locked.fingerprint_of(
        workspace.member(&named(member)).expect("the member"),
        pinned,
    )
}

fn fingerprint(workspace: &Path, commit: &Commit, member: &str) -> Fingerprint {
    fingerprint_reading(workspace, commit, member, no_repository)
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

fn a_member_with_a_test_dependency(seeding: &mut Seeding) -> (TempDir, Commit) {
    let workspace = a_repository(seeding);
    let commit = committed(
        seeding,
        workspace.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"alpha\"]\n"),
            (
                "alpha/Cargo.toml",
                &manifest(
                    "alpha",
                    "[dependencies]\nleft-pad = \"1\"\n[dev-dependencies]\npad-check = \"1\"\n",
                ),
            ),
            ("alpha/src/main.rs", "fn main() {}\n"),
            ("Cargo.lock", &locking("1.0.0", "1.0.0")),
        ],
    );
    (workspace, commit)
}

#[test]
fn a_version_only_tests_use_leaves_the_fingerprint_equal_and_one_a_build_uses_does_not() {
    let mut seeding = seeding::seeding!();
    let (workspace, before) = a_member_with_a_test_dependency(&mut seeding);
    let at = workspace.path();
    let tested = committed(
        &mut seeding,
        at,
        &[("Cargo.lock", &locking("1.0.0", "1.0.1"))],
    );
    let built = committed(
        &mut seeding,
        at,
        &[("Cargo.lock", &locking("1.0.1", "1.0.1"))],
    );

    let [before, tested, built] =
        [before, tested, built].map(|commit| fingerprint(at, &commit, "alpha"));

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
    let mut seeding = seeding::seeding!();
    let (workspace, before) = a_member_with_a_test_dependency(&mut seeding);
    let after = committed(
        &mut seeding,
        workspace.path(),
        &[("alpha/src/main.rs", "fn main() { std::process::abort() }\n")],
    );

    let [before, after] =
        [before, after].map(|commit| fingerprint(workspace.path(), &commit, "alpha"));

    assert_eq!(
        after.difference_from(&before),
        Some(FingerprintDifference::Content)
    );
}

fn drifts_once_the_shared_requirement_moves(
    seeding: &mut Seeding,
    inheriting: &str,
) -> Option<FingerprintDifference> {
    let workspace = a_repository(seeding);
    let at = workspace.path();
    let root = |requirement: &str| {
        format!(
            "[workspace]\nmembers = [\"alpha\"]\n[workspace.dependencies]\n\
             left-pad = \"{requirement}\"\n"
        )
    };
    let before = committed(
        seeding,
        at,
        &[
            ("Cargo.toml", &root("1")),
            ("alpha/Cargo.toml", &manifest("alpha", inheriting)),
            ("alpha/src/main.rs", "fn main() {}\n"),
            ("Cargo.lock", &locking("1.0.0", "1.0.0")),
        ],
    );
    let after = committed(seeding, at, &[("Cargo.toml", &root("1.0"))]);
    let [before, after] = [before, after].map(|commit| fingerprint(at, &commit, "alpha"));
    after.difference_from(&before)
}

#[test]
fn a_requirement_only_tests_inherit_leaves_the_fingerprint_equal() {
    let mut seeding = seeding::seeding!();
    let inheriting = [
        "[dev-dependencies]\nleft-pad.workspace = true\n",
        "[target.'cfg(unix)'.dev-dependencies]\nleft-pad.workspace = true\n",
    ];

    let drifts = inheriting
        .map(|inheriting| drifts_once_the_shared_requirement_moves(&mut seeding, inheriting));

    assert_eq!(drifts, [None, None]);
}

#[test]
fn a_requirement_a_build_inherits_is_part_of_the_fingerprint() {
    let mut seeding = seeding::seeding!();
    let inheriting = [
        "[dependencies]\nleft-pad.workspace = true\n",
        "[build-dependencies]\nleft-pad.workspace = true\n",
        "[target.'cfg(unix)'.dependencies]\nleft-pad.workspace = true\n",
        "[dependencies]\nleft-pad.workspace = true\n[dev-dependencies]\nleft-pad.workspace = true\n",
    ];

    let drifts = inheriting
        .map(|inheriting| drifts_once_the_shared_requirement_moves(&mut seeding, inheriting));

    assert_eq!(drifts, [Some(FingerprintDifference::Dependencies); 4]);
}

fn vendored_workspace(requirement: &str) -> String {
    format!(
        "[workspace]\nmembers = [\"inner\"]\n[workspace.dependencies]\nitoa = \"{requirement}\"\n"
    )
}

fn a_member_reaching_an_outside_package(seeding: &mut Seeding) -> (TempDir, Commit) {
    let workspace = a_repository(seeding);
    let lock = [
        "version = 4\n".to_owned(),
        entry("alpha", "0.1.0", "", &["inner"]),
        entry("inner", "0.1.0", "", &["itoa"]),
        entry("itoa", "1.0.0", REGISTRY, &[]),
    ]
    .concat();
    let commit = committed(
        seeding,
        workspace.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"alpha\"]\nexclude = [\"vendored\"]\n",
            ),
            (
                "alpha/Cargo.toml",
                &manifest(
                    "alpha",
                    "[dependencies]\ninner = { path = \"../vendored/inner\" }\n",
                ),
            ),
            ("alpha/src/main.rs", "fn main() {}\n"),
            ("vendored/Cargo.toml", &vendored_workspace("1")),
            (
                "vendored/inner/Cargo.toml",
                &manifest("inner", "[dependencies]\nitoa.workspace = true\n"),
            ),
            ("vendored/inner/src/lib.rs", ""),
            ("Cargo.lock", &lock),
        ],
    );
    (workspace, commit)
}

#[test]
fn what_a_package_outside_the_workspace_inherits_is_part_of_the_fingerprint() {
    let mut seeding = seeding::seeding!();
    let (workspace, before) = a_member_reaching_an_outside_package(&mut seeding);
    let after = committed(
        &mut seeding,
        workspace.path(),
        &[("vendored/Cargo.toml", &vendored_workspace("1.0"))],
    );

    let [before, after] =
        [before, after].map(|commit| fingerprint(workspace.path(), &commit, "alpha"));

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

struct Shared {
    repository: TempDir,
    first: Commit,
}

impl Shared {
    fn seeded(seeding: &mut Seeding) -> Self {
        let repository = a_repository(seeding);
        let first = committed(
            seeding,
            repository.path(),
            &[
                ("Cargo.toml", &shared_workspace("1", "")),
                (
                    "clock/Cargo.toml",
                    &manifest(
                        "clock",
                        "[dependencies]\ninstants = { path = \"../instants\" }\n",
                    ),
                ),
                ("clock/src/lib.rs", "pub fn now() {}\n"),
                (
                    "instants/Cargo.toml",
                    &manifest("instants", "[dependencies]\nitoa.workspace = true\n"),
                ),
                ("instants/src/lib.rs", "pub fn instant() {}\n"),
                ("seeding/Cargo.toml", &manifest("seeding", "")),
                ("seeding/src/lib.rs", "pub fn seed() {}\n"),
            ],
        );
        Self { repository, first }
    }

    fn path(&self) -> &Path {
        self.repository.path()
    }
}

fn pinning(seeding: &mut Seeding, workspace: &Path, pin: &Commit) -> Commit {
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
    committed(
        seeding,
        workspace,
        &[
            (
                "Cargo.toml",
                &format!(
                    "[workspace]\nmembers = [\"alpha\", \"delta\"]\n[workspace.dependencies]\n\
                     clock = {pinned}\nseeding = {pinned}\n\
                     [patch.crates-io]\ninstants = {pinned}\n"
                ),
            ),
            (
                "alpha/Cargo.toml",
                &manifest("alpha", "[dependencies]\nclock.workspace = true\n"),
            ),
            ("alpha/src/main.rs", "fn main() {}\n"),
            (
                "delta/Cargo.toml",
                &manifest("delta", "[dependencies]\nseeding.workspace = true\n"),
            ),
            ("delta/src/main.rs", "fn main() {}\n"),
            ("Cargo.lock", &lock),
        ],
    )
}

fn moved_between(
    seeding: &mut Seeding,
    pins: [&Commit; 2],
    member: &str,
    read: impl Fn(&Commit) -> Result<Option<Repository>, Unreadable>,
) -> Option<FingerprintDifference> {
    let workspace = a_repository(seeding);
    let [before, after] = pins.map(|pin| {
        let commit = pinning(seeding, workspace.path(), pin);
        fingerprint_reading(workspace.path(), &commit, member, &read)
    });
    after.difference_from(&before)
}

fn drifts_once_shared_holds(
    seeding: &mut Seeding,
    member: &str,
    files: &[(&str, &str)],
) -> Option<FingerprintDifference> {
    let shared = Shared::seeded(seeding);
    let second = committed(seeding, shared.path(), files);
    moved_between(
        seeding,
        [&shared.first, &second],
        member,
        read_from(shared.path()),
    )
}

#[test]
fn a_moved_pin_drifts_only_the_member_whose_shared_crate_changed() {
    let mut seeding = seeding::seeding!();
    let changed = [("seeding/src/lib.rs", "pub fn seeded() {}\n")];

    assert_eq!(
        drifts_once_shared_holds(&mut seeding, "alpha", &changed),
        None
    );
    assert_eq!(
        drifts_once_shared_holds(&mut seeding, "delta", &changed),
        Some(FingerprintDifference::Dependencies)
    );
}

#[test]
fn a_moved_pin_drifts_a_member_whose_shared_crate_builds_on_one_that_changed() {
    let mut seeding = seeding::seeding!();
    let changed = [("instants/src/lib.rs", "pub fn moment() {}\n")];

    assert_eq!(
        drifts_once_shared_holds(&mut seeding, "alpha", &changed),
        Some(FingerprintDifference::Dependencies)
    );
}

#[test]
fn what_cargo_ignores_in_a_pinned_repository_leaves_the_fingerprint_equal() {
    let mut seeding = seeding::seeding!();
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

    let drifts = ignored.each_ref().map(|(file, content)| {
        drifts_once_shared_holds(&mut seeding, "alpha", &[(file, content.as_str())])
    });

    assert_eq!(drifts, [None; 5]);
}

fn a_member_taking_clock_at(
    seeding: &mut Seeding,
    workspace: &Path,
    [direct, through_delta]: [&Commit; 2],
) -> Commit {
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
    committed(
        seeding,
        workspace,
        &[
            (
                "Cargo.toml",
                &format!(
                    "[workspace]\nmembers = [\"alpha\", \"delta\"]\n[workspace.dependencies]\n{}",
                    taking(direct)
                ),
            ),
            (
                "alpha/Cargo.toml",
                &manifest(
                    "alpha",
                    "[dependencies]\nclock.workspace = true\ndelta = { path = \"../delta\" }\n",
                ),
            ),
            ("alpha/src/main.rs", "fn main() {}\n"),
            (
                "delta/Cargo.toml",
                &manifest(
                    "delta",
                    &format!("[dependencies]\n{}", taking(through_delta)),
                ),
            ),
            ("delta/src/lib.rs", ""),
            ("Cargo.lock", &lock),
        ],
    )
}

#[test]
fn a_package_pinned_twice_is_compared_by_its_contents_whichever_pin_sorts_first() {
    let mut seeding = seeding::seeding!();
    let shared = Shared::seeded(&mut seeding);
    let of_one_content: Vec<Commit> = (0..8)
        .map(|_| {
            a_commit(&mut seeding)
                .touching("README.md")
                .made_in(shared.path())
        })
        .collect();
    let another = loop {
        let content = format!("pub fn now() {{}} // {}\n", git_seeding::word(&mut seeding));
        let another = committed(
            &mut seeding,
            shared.path(),
            &[("clock/src/lib.rs", content.as_str())],
        );
        if of_one_content.iter().any(|commit| *commit < another)
            && of_one_content.iter().any(|commit| *commit > another)
        {
            break another;
        }
    };
    let [lowest, highest] = [of_one_content.iter().min(), of_one_content.iter().max()]
        .map(|commit| commit.expect("a commit of the one content"));
    let workspace = a_repository(&mut seeding);

    let [before, after] = [lowest, highest].map(|direct| {
        let commit = a_member_taking_clock_at(&mut seeding, workspace.path(), [direct, &another]);
        fingerprint_reading(workspace.path(), &commit, "alpha", read_from(shared.path()))
    });

    assert_eq!(before.pinned_packages.len(), 2);
    assert_eq!(after.difference_from(&before), None);
}

#[test]
fn a_changed_binding_in_a_pinned_repository_drifts_only_the_member_whose_crate_inherits_it() {
    let mut seeding = seeding::seeding!();
    let another_requirement = shared_workspace("1.0", "");
    let changed = [("Cargo.toml", another_requirement.as_str())];

    assert_eq!(
        drifts_once_shared_holds(&mut seeding, "alpha", &changed),
        Some(FingerprintDifference::Dependencies)
    );
    assert_eq!(
        drifts_once_shared_holds(&mut seeding, "delta", &changed),
        None
    );
}

#[test]
fn a_pin_no_repository_holds_is_compared_by_its_commit() {
    let mut seeding = seeding::seeding!();
    let shared = Shared::seeded(&mut seeding);
    let second = committed(
        &mut seeding,
        shared.path(),
        &[("seeding/src/lib.rs", "pub fn seeded() {}\n")],
    );
    let (first, second) = (&shared.first, &second);

    let moved = moved_between(&mut seeding, [first, second], "alpha", no_repository);
    let unmoved = moved_between(&mut seeding, [first, first], "alpha", no_repository);

    assert_eq!(moved, Some(FingerprintDifference::Dependencies));
    assert_eq!(unmoved, None);
}

#[test]
fn a_pinned_repository_that_does_not_load_is_compared_by_its_commit() {
    let mut seeding = seeding::seeding!();
    let shared = Shared::seeded(&mut seeding);
    let refused = committed(
        &mut seeding,
        shared.path(),
        &[(
            "seeding/Cargo.toml",
            "[package]\nname = \"seeding\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )],
    );
    let workspace = a_repository(&mut seeding);
    let commit = pinning(&mut seeding, workspace.path(), &refused);

    let alpha = fingerprint_reading(workspace.path(), &commit, "alpha", read_from(shared.path()));

    let built_from: Vec<PinnedSource> = alpha
        .pinned_packages
        .into_iter()
        .map(|package| package.built_from)
        .collect();
    assert_eq!(
        built_from,
        [
            PinnedSource::Commit(refused.clone()),
            PinnedSource::Commit(refused)
        ]
    );
}

#[track_caller]
fn lose(repository: &Path, revision: &str) {
    let object = git(repository, &["rev-parse", revision]);
    let (folder, file) = object.split_at(2);
    std::fs::remove_file(repository.join(".git/objects").join(folder).join(file))
        .expect("the object is stored loose");
}

fn faults_reading_a_shared_repository_without(
    seeding: &mut Seeding,
    lost: &str,
) -> (Vec<PinnedSource>, Vec<(Commit, String)>, String) {
    let shared = Shared::seeded(seeding);
    lose(shared.path(), lost);
    let workspace = a_repository(seeding);
    let commit = pinning(seeding, workspace.path(), &shared.first);
    let pinned = PinnedRepositories::read_by(read_from(shared.path()));

    let delta = fingerprint_through(workspace.path(), &commit, "delta", &pinned);

    let faults = pinned
        .into_faults()
        .map(|(commit, fault)| (commit, fault.to_string()))
        .collect();
    let built_from = delta
        .pinned_packages
        .into_iter()
        .map(|pinned| pinned.built_from)
        .collect();
    (built_from, faults, shared.first.to_string())
}

#[test]
fn a_pinned_repository_that_does_not_read_is_compared_by_its_commit_and_its_fault_is_kept() {
    let mut seeding = seeding::seeding!();
    for lost in ["HEAD^{tree}", "HEAD:clock", "HEAD:Cargo.toml"] {
        let (built_from, faults, pin) =
            faults_reading_a_shared_repository_without(&mut seeding, lost);

        let pin = Commit::try_from(pin).expect("a full commit");
        assert_eq!(built_from, [PinnedSource::Commit(pin.clone())], "{lost}");
        let [(commit, fault)] = faults.as_slice() else {
            panic!("expected one fault for {lost}, got {faults:?}");
        };
        assert_eq!(commit, &pin);
        assert!(fault.contains(".git: "), "{fault}");
    }
}

#[test]
fn a_repository_that_could_not_be_looked_for_is_a_fault_naming_the_commit_wanted() {
    let mut seeding = seeding::seeding!();
    let shared = Shared::seeded(&mut seeding);
    let workspace = a_repository(&mut seeding);
    let commit = pinning(&mut seeding, workspace.path(), &shared.first);
    let pinned = PinnedRepositories::read_by(|_| Err("the shelf is locked"));

    fingerprint_through(workspace.path(), &commit, "delta", &pinned);

    let faults: Vec<(Commit, String)> = pinned
        .into_faults()
        .map(|(commit, fault)| (commit, fault.to_string()))
        .collect();
    assert_eq!(faults, [(shared.first, "the shelf is locked".to_owned())]);
}

#[test]
fn a_pin_no_repository_holds_or_whose_workspace_is_refused_is_no_fault() {
    let mut seeding = seeding::seeding!();
    let shared = Shared::seeded(&mut seeding);
    let refused = committed(
        &mut seeding,
        shared.path(),
        &[("Cargo.toml", "[workspace\n")],
    );
    let workspace = a_repository(&mut seeding);
    let commit = pinning(&mut seeding, workspace.path(), &refused);
    let absent = PinnedRepositories::read_by(no_repository);
    let unloadable = PinnedRepositories::read_by(read_from(shared.path()));

    fingerprint_through(workspace.path(), &commit, "delta", &absent);
    fingerprint_through(workspace.path(), &commit, "delta", &unloadable);

    assert_eq!(absent.into_faults().count(), 0);
    assert_eq!(unloadable.into_faults().count(), 0);
}

#[test]
fn a_pinned_repository_is_read_once_however_many_packages_it_holds() {
    let mut seeding = seeding::seeding!();
    let shared = Shared::seeded(&mut seeding);
    let workspace = a_repository(&mut seeding);
    let commit = pinning(&mut seeding, workspace.path(), &shared.first);
    let read = read_from(shared.path());
    let reads = Cell::new(0);

    let alpha = fingerprint_reading(workspace.path(), &commit, "alpha", |commit| {
        reads.set(reads.get() + 1);
        read(commit)
    });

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
