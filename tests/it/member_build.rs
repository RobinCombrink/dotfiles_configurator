use {
    crate::{
        declarations::Reporting,
        process_of_its_own,
        workspace_sources::{of_the_source, resolved},
    },
    configuration::{BuildProfile, Host, PackageName},
    dotfiles_configurator::{
        configuration_source::AbsoluteDirectory,
        machine::{
            MemberInstall, Placement, UnmovedPrograms, WorkspaceBuild, WorkspaceSource,
            build_reading::WorkspaceBuilt,
            local::{member_build, workspace},
            workspace_reading::WorkspaceReading,
        },
        pinned_source::PinnedSource,
        reporting::RunKind,
    },
    git_names::Commit,
    git_seeding::{
        a_bare_origin_and_its_clone, a_clone_of, a_commit, a_committed_repository, a_repository,
        file_url_of, git, head_of,
    },
    seeding::Seeding,
    std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
        process::Command,
    },
    tempfile::TempDir,
};

fn building_in_a_process_of_its_own(test: &str, scenario: impl AsyncFnOnce()) {
    if let Some(apart) = process_of_its_own::running(&format!("member_build::{test}"), scenario) {
        apart.succeeds();
    }
}

fn cargo_home() -> PathBuf {
    std::env::var_os("CARGO_HOME")
        .expect("the cargo home this process was given")
        .into()
}

fn workspace_read_from(clone: &Path) -> WorkspaceReading {
    workspace::read(
        clone,
        &cargo_home(),
        Reporting::opening(RunKind::Plan).report(),
    )
    .expect("a workspace that reads")
    .expect("a clone")
    .on(Host::Workstation)
}

const STAMPING: &str = r#"
fn main() {
    let watched = [".", "../../Cargo.toml", "../../Cargo.lock"];
    for path in watched {
        println!("cargo::rerun-if-changed={path}");
    }
    let asked = std::process::Command::new("git")
        .args(["log", "-1", "--format=%H", "--"])
        .args(watched)
        .output()
        .expect("git runs");
    let commit = String::from_utf8(asked.stdout).expect("git speaks text");
    println!("cargo::rustc-env=COMMIT={}", commit.trim());
}
"#;

const STEADY: &str = "fn main() {}\n";
const BROKEN: &str = "fn main() { this does not compile }\n";

fn reporting_and_saying(word: &str) -> String {
    format!(
        "fn main() {{ println!(\"reporter {{}} {word} {{}}\", env!(\"COMMIT\"), helper::word()); }}\n"
    )
}

struct Fixture {
    seeding: Seeding,
    scratch: TempDir,
    helper: TempDir,
    profile: Option<BuildProfile>,
}

impl Fixture {
    fn seeded(mut seeding: Seeding) -> Self {
        let scratch = tempfile::tempdir().expect("a scratch directory");
        let helper = a_repository(&mut seeding);
        a_bare_origin_and_its_clone(
            &mut seeding,
            &scratch.path().join("origin"),
            &scratch.path().join("clones").join("tools"),
        );
        let fixture = Self {
            seeding,
            scratch,
            helper,
            profile: None,
        };
        fixture.write(".gitattributes", "* -text\n");
        fixture.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n",
        );
        for member in ["reporter", "steady", "fickle"] {
            fixture.write(
                &format!("crates/{member}/Cargo.toml"),
                &manifest_of(member, ""),
            );
            fixture.write(&format!("crates/{member}/src/main.rs"), STEADY);
        }
        fixture.write("crates/reporter/build.rs", STAMPING);
        fixture
    }

    fn clone(&self) -> PathBuf {
        self.scratch.path().join("clones").join("tools")
    }

    fn build_cache(&self) -> PathBuf {
        self.scratch.path().join("build-cache")
    }

    fn bin(&self, name: &str) -> PathBuf {
        self.scratch.path().join(name)
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.clone().join(relative);
        fs::create_dir_all(path.parent().expect("a file's directory")).expect("the directory");
        fs::write(path, contents).expect("the file");
    }

    fn move_the_helper_to(&mut self, word: &str) {
        fs::write(
            self.helper.path().join("Cargo.toml"),
            "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .expect("the helper's manifest");
        git(self.helper.path(), &["add", "Cargo.toml"]);
        let revision = a_commit(&mut self.seeding)
            .holding(
                "src/lib.rs",
                &format!("pub fn word() -> &'static str {{ \"{word}\" }}\n"),
            )
            .made_in(self.helper.path());
        self.write(
            "crates/reporter/Cargo.toml",
            &manifest_of(
                "reporter",
                &format!(
                    "[dependencies]\nhelper = {{ git = \"{}\", rev = \"{revision}\" }}\n",
                    file_url_of(self.helper.path())
                ),
            ),
        );
    }

    fn publish(&self) -> WorkspaceReading {
        let clone = self.clone();
        let locked = Command::new("cargo")
            .args(["generate-lockfile"])
            .current_dir(&clone)
            .env("CARGO_NET_GIT_FETCH_WITH_CLI", "true")
            .output()
            .expect("cargo runs");
        assert!(locked.status.success(), "{locked:?}");
        git(&clone, &["add", "--all"]);
        git(
            &clone,
            &["commit", "--quiet", "--message", "chore: publish"],
        );
        git(&clone, &["push", "--quiet", "origin", "main"]);

        workspace_read_from(&clone)
    }

    async fn installed(
        &self,
        crate_name: &str,
        from: &Path,
        reading: &WorkspaceReading,
    ) -> anyhow::Result<Placement<UnmovedPrograms>> {
        let reporting = Reporting::opening(RunKind::Apply);
        self.installed_reported_to(crate_name, from, reading, &reporting)
            .await
    }

    async fn installed_reported_to(
        &self,
        crate_name: &str,
        from: &Path,
        reading: &WorkspaceReading,
        reporting: &Reporting,
    ) -> anyhow::Result<Placement<UnmovedPrograms>> {
        let crate_name = PackageName::try_from(crate_name).expect("a package name");
        let install = MemberInstall {
            source: WorkspaceSource::of(from.to_path_buf(), reading.revision.clone())
                .expect("a clone directory with a name"),
            profile: self.profile.clone(),
            directory: reading.members[&crate_name].directory.clone(),
            crate_name,
        };
        member_build::install(
            &install,
            &self.build_cache(),
            &self.bin("bin"),
            reporting.report(),
        )
        .await
    }

    fn another_clone_of_the_same_name_whose_reporter_says(&mut self, word: &str) -> PathBuf {
        let another = self.scratch.path().join("elsewhere").join("tools");
        a_clone_of(
            &mut self.seeding,
            &self.scratch.path().join("origin"),
            &another,
        );
        a_commit(&mut self.seeding)
            .holding("crates/reporter/src/main.rs", &reporting_and_saying(word))
            .made_in(&another);
        git(&another, &["push", "--quiet", "origin", "main"]);
        another
    }

    async fn built(&self, reading: &WorkspaceReading) -> (WorkspaceBuilt, String) {
        self.built_from(&self.clone(), reading).await
    }

    async fn built_from(
        &self,
        from: &Path,
        reading: &WorkspaceReading,
    ) -> (WorkspaceBuilt, String) {
        let reporting = Reporting::opening(RunKind::Apply);
        let build = WorkspaceBuild::of(
            from.to_path_buf(),
            reading,
            self.profile.clone(),
            reading.members.keys().cloned(),
        )
        .expect("members to build");
        let built = member_build::build(&build, &self.build_cache(), reporting.report()).await;
        let log = fs::read_to_string(reporting.report().log_path()).expect("the run's log");
        (built, log)
    }
}

fn manifest_of(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{rest}")
}

fn place_all(built: &WorkspaceBuilt, bin: &Path) -> Vec<Placement<UnmovedPrograms>> {
    built
        .members
        .iter()
        .map(|member| member_build::place(member, bin).expect("a binary placed"))
        .collect()
}

fn members_of(built: &WorkspaceBuilt) -> BTreeSet<PackageName> {
    built
        .members
        .iter()
        .map(|member| member.crate_name.clone())
        .collect()
}

fn named(names: &[&str]) -> BTreeSet<PackageName> {
    names
        .iter()
        .map(|name| PackageName::try_from(*name).expect("a package name"))
        .collect()
}

fn placed_in(bin: &Path) -> BTreeSet<String> {
    fs::read_dir(bin)
        .expect("a bin directory")
        .map(|entry| {
            entry
                .expect("an entry")
                .path()
                .file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

const SAYING_ITS_PROFILE: &str = r#"
fn main() {
    println!("{}", if cfg!(debug_assertions) { "cloud" } else { "release" });
}
"#;

fn defining_the_cloud_profile(seeding: Seeding, built_with: &str) -> Fixture {
    let fixture = Fixture {
        profile: Some(BuildProfile::from(built_with)),
        ..Fixture::seeded(seeding)
    };
    fixture.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n\n\
         [profile.cloud]\ninherits = \"release\"\ndebug-assertions = true\n",
    );
    fixture.write("crates/reporter/src/main.rs", SAYING_ITS_PROFILE);
    fixture
}

#[test]
fn a_named_profile_is_built_with_and_the_install_reuses_what_the_build_made() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_named_profile_is_built_with_and_the_install_reuses_what_the_build_made",
        async || {
            let fixture = defining_the_cloud_profile(seeding, "cloud");
            let reading = fixture.publish();

            let (built, _) = fixture.built(&reading).await;
            place_all(&built, &fixture.bin("placed"));
            let reporting = Reporting::opening(RunKind::Apply);
            fixture
                .installed_reported_to("reporter", &fixture.clone(), &reading, &reporting)
                .await
                .expect("the reporter installed");

            let log = fs::read_to_string(reporting.report().log_path()).expect("the run's log");
            assert_eq!(
                (
                    members_of(&built),
                    what_the_reporter_says(&fixture.bin("placed")),
                    what_the_reporter_says(&fixture.bin("bin")),
                    log.contains("Finished `cloud` profile"),
                    log.contains("Compiling"),
                ),
                (
                    named(&["fickle", "reporter", "steady"]),
                    "cloud".to_owned(),
                    "cloud".to_owned(),
                    true,
                    false,
                ),
                "{log}"
            );
        },
    );
}

#[test]
fn a_profile_the_workspace_does_not_define_is_the_builds_failure_in_cargos_words() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_profile_the_workspace_does_not_define_is_the_builds_failure_in_cargos_words",
        async || {
            let fixture = defining_the_cloud_profile(seeding, "nonesuch");

            let (built, _) = fixture.built(&fixture.publish()).await;

            let refusal = format!("{:#}", built.unfinished.expect("a build cargo refused"));
            assert_eq!(built.members, []);
            assert!(
                refusal.contains("profile `nonesuch` is not defined"),
                "{refusal}"
            );
        },
    );
}

fn saying(word: &str) -> String {
    format!("fn main() {{ println!(\"{word}\"); }}\n")
}

fn checkout_declared_from(directory: &Path) -> PathBuf {
    let source = PinnedSource::in_a_checkout(
        &AbsoluteDirectory::of(directory.to_path_buf()).expect("an absolute directory"),
    )
    .expect("a source inside a checkout");
    resolved(vec![(source.location(), of_the_source())]).workspaces[0].clone_directory()
}

async fn assert_only_the_upstream_is_built(
    fixture: &mut Fixture,
    checkout: &Path,
    upstream: &Commit,
) {
    let reporter = checkout.join("crates/reporter/src/main.rs");
    let unpushed = a_commit(&mut fixture.seeding)
        .holding("crates/reporter/src/main.rs", &saying("unpushed"))
        .made_in(checkout);
    fs::write(&reporter, saying("uncommitted")).expect("an edit");
    let branch = branch_of(checkout);

    let declared = checkout_declared_from(&checkout.join("crates"));
    let reading = workspace_read_from(&declared);
    let (built, log) = fixture.built_from(&declared, &reading).await;
    place_all(&built, &fixture.bin("placed"));
    fixture
        .installed("reporter", &declared, &reading)
        .await
        .expect("the reporter installed");

    let source = WorkspaceSource::of(declared, reading.revision.clone())
        .expect("a checkout directory with a name");
    assert_eq!(
        (
            &reading.revision,
            head_of(&source.directory(&fixture.build_cache())),
            what_the_reporter_says(&fixture.bin("placed")),
            what_the_reporter_says(&fixture.bin("bin")),
        ),
        (
            upstream,
            upstream.clone(),
            "pushed".to_owned(),
            "pushed".to_owned()
        ),
        "{log}"
    );
    assert_eq!(
        (
            head_of(checkout),
            branch_of(checkout),
            fs::read_to_string(&reporter).expect("the edit"),
        ),
        (unpushed, branch, saying("uncommitted"))
    );
}

fn branch_of(checkout: &Path) -> String {
    git(checkout, &["symbolic-ref", "HEAD"])
}

#[test]
fn only_what_a_checkouts_upstream_holds_is_built_and_the_checkout_stays_as_it_was() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "only_what_a_checkouts_upstream_holds_is_built_and_the_checkout_stays_as_it_was",
        async || {
            let mut fixture = Fixture::seeded(seeding);
            fixture.write("crates/reporter/src/main.rs", &saying("pushed"));
            let upstream = fixture.publish().revision;
            let checkout = fixture.clone();

            assert_only_the_upstream_is_built(&mut fixture, &checkout, &upstream).await;
        },
    );
}

#[test]
fn a_linked_worktree_is_built_at_the_upstream_of_the_branch_it_has_checked_out() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_linked_worktree_is_built_at_the_upstream_of_the_branch_it_has_checked_out",
        async || {
            let mut fixture = Fixture::seeded(seeding);
            fixture.write("crates/reporter/src/main.rs", &saying("pushed"));
            let upstream = fixture.publish().revision;
            let linked = fixture.scratch.path().join("linked");
            git(
                &fixture.clone(),
                &[
                    "worktree",
                    "add",
                    "--quiet",
                    "--track",
                    "-b",
                    "lane",
                    &linked.display().to_string(),
                    "origin/main",
                ],
            );
            fixture.write("crates/reporter/src/main.rs", &saying("main moved on"));
            fixture.publish();
            git(
                &fixture.clone(),
                &["update-ref", "refs/remotes/origin/lane", upstream.as_str()],
            );
            git(
                &linked,
                &["branch", "--quiet", "--set-upstream-to", "origin/lane"],
            );

            assert_only_the_upstream_is_built(&mut fixture, &linked, &upstream).await;
        },
    );
}

fn what_the_reporter_says(bin: &Path) -> String {
    let said = Command::new(bin.join(format!("reporter{}", std::env::consts::EXE_SUFFIX)))
        .output()
        .expect("the placed binary runs");
    String::from_utf8(said.stdout)
        .expect("it speaks text")
        .trim()
        .to_owned()
}

#[test]
fn a_member_built_at_one_revision_and_then_another_is_placed_as_the_later_one() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_member_built_at_one_revision_and_then_another_is_placed_as_the_later_one",
        async || {
            let mut fixture = Fixture::seeded(seeding);
            fixture.write(
                "crates/reporter/src/main.rs",
                &reporting_and_saying("earlier"),
            );
            fixture.move_the_helper_to("old");
            let earlier = fixture.publish();
            let (built_earlier, _) = fixture.built(&earlier).await;
            place_all(&built_earlier, &fixture.bin("bin"));
            let said_earlier = what_the_reporter_says(&fixture.bin("bin"));

            fixture.write(
                "crates/reporter/src/main.rs",
                &reporting_and_saying("later"),
            );
            fixture.move_the_helper_to("new");
            let later = fixture.publish();
            let (built_later, _) = fixture.built(&later).await;
            place_all(&built_later, &fixture.bin("bin"));

            assert_eq!(
                (said_earlier, what_the_reporter_says(&fixture.bin("bin"))),
                (
                    format!("reporter {} earlier old", earlier.revision),
                    format!("reporter {} later new", later.revision),
                )
            );
        },
    );
}

#[test]
fn a_member_installed_at_one_revision_and_then_another_is_placed_as_the_later_one() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_member_installed_at_one_revision_and_then_another_is_placed_as_the_later_one",
        async || {
            let mut fixture = Fixture::seeded(seeding);
            let mut said = Vec::new();
            let mut published = Vec::new();
            for word in ["earlier", "later"] {
                fixture.write("crates/reporter/src/main.rs", &reporting_and_saying(word));
                fixture.move_the_helper_to(word);
                let reading = fixture.publish();
                fixture
                    .installed("reporter", &fixture.clone(), &reading)
                    .await
                    .expect("the reporter installed");
                said.push(what_the_reporter_says(&fixture.bin("bin")));
                published.push(format!("reporter {} {word} {word}", reading.revision));
            }

            assert_eq!(said, published);
        },
    );
}

#[test]
fn a_member_installs_its_own_clones_commit_while_the_worktree_is_at_another_clones() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_member_installs_its_own_clones_commit_while_the_worktree_is_at_another_clones",
        async || {
            let mut fixture = Fixture::seeded(seeding);
            fixture.write("crates/reporter/src/main.rs", &reporting_and_saying("ours"));
            fixture.move_the_helper_to("helped");
            let ours = fixture.publish();
            let another = fixture.another_clone_of_the_same_name_whose_reporter_says("theirs");
            let theirs = workspace_read_from(&another);

            let mut said = Vec::new();
            for (clone, reading) in [(another, &theirs), (fixture.clone(), &ours)] {
                fixture
                    .installed("reporter", &clone, reading)
                    .await
                    .expect("the reporter installed");
                said.push(what_the_reporter_says(&fixture.bin("bin")));
            }

            assert_eq!(
                said,
                [
                    format!("reporter {} theirs helped", theirs.revision),
                    format!("reporter {} ours helped", ours.revision),
                ]
            );
        },
    );
}

#[test]
fn a_member_whose_worktree_cannot_be_put_at_its_revision_fails_naming_it_and_places_nothing() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_member_whose_worktree_cannot_be_put_at_its_revision_fails_naming_it_and_places_nothing",
        async || {
            let fixture = Fixture::seeded(seeding);
            let published = fixture.publish();
            fixture.built(&published).await;
            let held_by_no_clone = "0123456789abcdef0123456789abcdef01234567";
            let unheld = WorkspaceReading {
                revision: Commit::try_from(held_by_no_clone).expect("a full commit"),
                ..published
            };

            let refusal = fixture
                .installed("steady", &fixture.clone(), &unheld)
                .await
                .expect_err("a revision no clone holds");

            assert!(
                format!("{refusal:#}").contains(held_by_no_clone),
                "{refusal:#}"
            );
            assert_names_the_member_and_its_workspace(&refusal, "steady", &fixture.clone());
            assert!(!fixture.bin("bin").exists());
        },
    );
}

#[track_caller]
fn assert_names_the_member_and_its_workspace(
    refusal: &anyhow::Error,
    crate_name: &str,
    workspace: &Path,
) {
    let said = refusal.to_string();
    let workspace = format!("the cargo workspace at {}", workspace.display());
    assert!(
        said.contains(crate_name) && said.contains(&workspace),
        "{refusal:#}"
    );
}

#[test]
fn a_member_cargo_cannot_install_fails_naming_it_and_its_workspace() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_member_cargo_cannot_install_fails_naming_it_and_its_workspace",
        async || {
            let fixture = Fixture::seeded(seeding);
            fixture.write("crates/fickle/src/main.rs", BROKEN);
            let published = fixture.publish();

            let refusal = fixture
                .installed("fickle", &fixture.clone(), &published)
                .await
                .expect_err("a member that does not compile");

            assert_names_the_member_and_its_workspace(&refusal, "fickle", &fixture.clone());
        },
    );
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorktreeStanding {
    clone: PathBuf,
    revision: String,
    locked: bool,
    changes: String,
    index_held: bool,
}

fn within_git_of(worktree: &Path, file: &str) -> PathBuf {
    worktree.join(git(worktree, &["rev-parse", "--git-path", file]).trim_end())
}

fn git_directory_shared_by(worktree: &Path) -> PathBuf {
    let shared = git(worktree, &["rev-parse", "--git-common-dir"]);
    fs::canonicalize(worktree.join(shared.trim_end())).expect("the clone's git directory")
}

fn standing_of(worktree: &Path) -> WorktreeStanding {
    WorktreeStanding {
        clone: git_directory_shared_by(worktree),
        revision: git(worktree, &["rev-parse", "HEAD"]).trim_end().to_owned(),
        locked: within_git_of(worktree, "locked").exists(),
        changes: git(worktree, &["status", "--porcelain"]),
        index_held: within_git_of(worktree, "index.lock").exists(),
    }
}

fn ready_at(clone: &Path, reading: &WorkspaceReading) -> WorktreeStanding {
    WorktreeStanding {
        clone: git_directory_shared_by(clone),
        revision: reading.revision.to_string(),
        locked: true,
        changes: String::new(),
        index_held: false,
    }
}

#[test]
fn a_clean_worktree_is_moved_so_a_member_no_commit_touched_is_not_compiled_again() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_clean_worktree_is_moved_so_a_member_no_commit_touched_is_not_compiled_again",
        async || {
            let fixture = Fixture::seeded(seeding);
            fixture.built(&fixture.publish()).await;
            let source = fixture.build_cache().join("tools-source");
            git(
                &fixture.clone(),
                &["worktree", "unlock", &source.display().to_string()],
            );

            fixture.write("crates/fickle/src/main.rs", "fn main() { print!(\"\"); }\n");
            let later = fixture.publish();
            let (built, log) = fixture.built(&later).await;

            assert_eq!(standing_of(&source), ready_at(&fixture.clone(), &later));
            assert_eq!(
                (
                    members_of(&built),
                    log.contains("Compiling fickle"),
                    log.contains("Compiling steady"),
                ),
                (named(&["fickle", "reporter", "steady"]), true, false),
                "{log}"
            );
        },
    );
}

#[test]
fn a_build_started_from_a_hook_of_another_repository_builds_its_own_and_leaves_that_one_alone() {
    let seeding = seeding::seeding!();
    let scenario = async || {
        let mut fixture = Fixture::seeded(seeding);
        fixture.write("crates/reporter/src/main.rs", &reporting_and_saying("ours"));
        fixture.move_the_helper_to("helped");
        let reading = fixture.publish();

        let (built, log) = fixture.built(&reading).await;
        place_all(&built, &fixture.bin("bin"));

        let source = fixture.build_cache().join("tools-source");
        assert_eq!(
            standing_of(&source),
            ready_at(&fixture.clone(), &reading),
            "{log}"
        );
        assert_eq!(
            what_the_reporter_says(&fixture.bin("bin")),
            format!("reporter {} ours helped", reading.revision)
        );
    };
    let Some(apart) = process_of_its_own::running(
        "member_build::a_build_started_from_a_hook_of_another_repository_builds_its_own_and_leaves_that_one_alone",
        scenario,
    ) else {
        return;
    };
    let hooked = a_committed_repository(&mut seeding::seeding!());
    let git_directory = hooked.path().join(".git");
    let held = || {
        (
            head_of(hooked.path()),
            fs::read(git_directory.join("index")).expect("its index"),
            git(hooked.path(), &["worktree", "list", "--porcelain"]),
        )
    };
    let before = held();

    apart
        .with("GIT_DIR", &git_directory)
        .with("GIT_WORK_TREE", hooked.path())
        .with("GIT_INDEX_FILE", git_directory.join("index"))
        .succeeds();

    assert_eq!(held(), before);
}

#[test]
fn a_worktree_whose_index_another_git_holds_fails_the_build_and_is_moved_once_it_is_let_go() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_worktree_whose_index_another_git_holds_fails_the_build_and_is_moved_once_it_is_let_go",
        async || {
            let fixture = Fixture::seeded(seeding);
            let earlier = fixture.publish();
            fixture.built(&earlier).await;
            let source = fixture.build_cache().join("tools-source");
            fixture.write("crates/fickle/src/main.rs", "fn main() { print!(\"\"); }\n");
            let later = fixture.publish();
            let index_lock = within_git_of(&source, "index.lock");
            fs::write(&index_lock, "").expect("a held index");

            let (held, _) = fixture.built(&later).await;
            let standing_while_held = standing_of(&source);
            fs::remove_file(index_lock).expect("the index let go");
            let (built, log) = fixture.built(&later).await;

            let refusal = format!("{:#}", held.unfinished.expect("a build git refused"));
            assert!(refusal.contains("index.lock"), "{refusal}");
            assert_eq!(held.members, []);
            assert_eq!(
                standing_while_held,
                WorktreeStanding {
                    index_held: true,
                    ..ready_at(&fixture.clone(), &earlier)
                }
            );
            assert_eq!(standing_of(&source), ready_at(&fixture.clone(), &later));
            assert_eq!(
                (
                    members_of(&built),
                    log.contains("Compiling fickle"),
                    log.contains("Compiling steady"),
                ),
                (named(&["fickle", "reporter", "steady"]), true, false),
                "{log}"
            );
        },
    );
}

#[test]
fn a_worktree_git_cannot_read_fails_the_build_and_keeps_what_it_holds() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_worktree_git_cannot_read_fails_the_build_and_keeps_what_it_holds",
        async || {
            let fixture = Fixture::seeded(seeding);
            let reading = fixture.publish();
            fixture.built(&reading).await;
            let source = fixture.build_cache().join("tools-source");
            let index = within_git_of(&source, "index");
            let pointer = source.join(".git");
            let [readable_index, readable_pointer] =
                [&index, &pointer].map(|file| fs::read(file).expect("a file git reads"));
            let edited = source.join("crates/steady/src/main.rs");
            fs::write(&edited, BROKEN).expect("an edit");

            fs::write(&index, "no index").expect("a damaged index");
            let (index_damaged, _) = fixture.built(&reading).await;
            fs::write(&index, readable_index).expect("the index as it was");
            fs::write(&pointer, "no pointer").expect("a damaged .git");
            let (pointer_damaged, _) = fixture.built(&reading).await;
            fs::write(&pointer, readable_pointer).expect("the .git as it was");

            for (damaged, naming) in [(index_damaged, "index"), (pointer_damaged, ".git")] {
                let refusal = format!("{:#}", damaged.unfinished.expect("a build refused"));
                assert!(
                    refusal.contains("is left as it is") && refusal.contains(naming),
                    "{refusal}"
                );
            }
            assert_eq!(
                fs::read_to_string(&edited).expect("the edit is still there"),
                BROKEN
            );
        },
    );
}

#[test]
fn a_worktree_that_is_dirty_or_not_its_clones_is_made_afresh_and_locked() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_worktree_that_is_dirty_or_not_its_clones_is_made_afresh_and_locked",
        async || {
            let mut fixture = Fixture::seeded(seeding);
            let reading = fixture.publish();
            let origin = fixture.scratch.path().join("origin");
            let another = fixture.scratch.path().join("elsewhere").join("tools");
            a_clone_of(&mut fixture.seeding, &origin, &another);
            fixture.built(&reading).await;
            let source = fixture.build_cache().join("tools-source");
            let spoils: [(&str, &dyn Fn()); 6] = [
                ("another clone's worktree", &|| {
                    fs::remove_dir_all(&source).expect("the worktree's directory");
                    git(
                        &another,
                        &[
                            "worktree",
                            "add",
                            "--quiet",
                            "--detach",
                            &source.display().to_string(),
                            reading.revision.as_str(),
                        ],
                    );
                }),
                ("a worktree of a clone that is gone", &|| {
                    fs::write(
                        source.join(".git"),
                        "gitdir: ../gone/.git/worktrees/tools\n",
                    )
                    .expect("the worktree's .git")
                }),
                ("an edited file", &|| {
                    fs::write(source.join("crates/steady/src/main.rs"), BROKEN).expect("an edit")
                }),
                ("a file nothing committed", &|| {
                    fs::write(source.join("stray.txt"), "stray").expect("a stray file")
                }),
                ("no .git of its own", &|| {
                    fs::remove_file(source.join(".git")).expect("the worktree's .git")
                }),
                ("no directory", &|| {
                    fs::remove_dir_all(&source).expect("the worktree's directory")
                }),
            ];

            let mut found = Vec::new();
            for (spoiled_by, spoil) in spoils {
                spoil();
                let (built, _) = fixture.built(&reading).await;
                found.push((spoiled_by, standing_of(&source), members_of(&built)));
            }

            let ready = |spoiled_by| {
                (
                    spoiled_by,
                    ready_at(&fixture.clone(), &reading),
                    named(&["fickle", "reporter", "steady"]),
                )
            };
            assert_eq!(found, spoils.map(|(spoiled_by, _)| ready(spoiled_by)));
        },
    );
}

#[test]
fn a_member_that_stops_building_has_no_binary_of_an_earlier_revision_placed() {
    let seeding = seeding::seeding!();
    building_in_a_process_of_its_own(
        "a_member_that_stops_building_has_no_binary_of_an_earlier_revision_placed",
        async || {
            let fixture = Fixture::seeded(seeding);
            let (built_earlier, _) = fixture.built(&fixture.publish()).await;

            fixture.write("crates/fickle/src/main.rs", BROKEN);
            let (built_later, _) = fixture.built(&fixture.publish()).await;
            place_all(&built_later, &fixture.bin("later"));

            assert_eq!(
                (
                    members_of(&built_earlier),
                    members_of(&built_later),
                    placed_in(&fixture.bin("later")),
                    built_later.unfinished.is_some(),
                ),
                (
                    named(&["fickle", "reporter", "steady"]),
                    named(&["reporter", "steady"]),
                    BTreeSet::from(["reporter".to_owned(), "steady".to_owned()]),
                    true,
                )
            );
        },
    );
}
