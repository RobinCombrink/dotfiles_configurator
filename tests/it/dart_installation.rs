use {
    crate::{declarations::Reporting, process_of_its_own},
    configuration::{
        DartPackage, DartPackageName, DartReference, DartSource, GitCommit, GitReferenceName,
        GitRemoteUrl, RepositorySubdirectory,
    },
    dotfiles_configurator::{
        machine::{
            Exited, FailedExit,
            dart_reading::{
                DartDrift, DartLocations, DartMirrors, DartReadFailure, DartReading, OtherSource,
                UnreadMirror,
            },
            local::dart::{self, MirrorsAskedOfGit, OriginReferences, PubMirrors, Unanswered},
        },
        reporting::RunKind,
    },
    git_reading::{RepositoryFault, Unreadable},
    git_seeding::{a_repository, git, head_of},
    std::{
        fs,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
};

const PACKAGE: &str = "coderabbit_findings";
const SUBDIRECTORY: &str = "tools/coderabbit-findings";
const EXECUTABLES: [&str; 2] = ["findings", "findings-server"];
const DECLARING_TWO_EXECUTABLES: &str = "name: coderabbit_findings\nversion: 1.0.0\n\
                                         executables:\n  findings:\n  findings-server: server\n";

struct NeverAsked;

impl PubMirrors for NeverAsked {
    fn listing(&self, _: &Path, name: &GitReferenceName) -> Result<OriginReferences, Unanswered> {
        panic!("the listing of {name} was asked for")
    }

    fn fetch(&self, _: &Path, name: &GitReferenceName) -> Result<(), Unanswered> {
        panic!("{name} was fetched")
    }
}

struct Listing(Result<OriginReferences, Unanswered>);

impl Listing {
    fn of_main_at(commit: &GitCommit) -> Self {
        Self(Ok(OriginReferences::naming([(
            "refs/heads/main",
            commit.as_str(),
        )])))
    }
}

impl PubMirrors for Listing {
    fn listing(&self, _: &Path, _: &GitReferenceName) -> Result<OriginReferences, Unanswered> {
        self.0.clone()
    }

    fn fetch(&self, _: &Path, _: &GitReferenceName) -> Result<(), Unanswered> {
        Err(refused())
    }
}

fn refused() -> Unanswered {
    Unanswered::Refused(FailedExit {
        exited: Exited::Code(128),
        standard_error: "the remote end hung up".to_owned(),
    })
}

fn forward_slashed(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

struct Origin {
    directory: TempDir,
}

impl Origin {
    fn holding(files: &[(&str, &str)]) -> Self {
        let origin = Self {
            directory: a_repository(&mut seeding::seeding!()),
        };
        origin.commit(files);
        origin
    }

    fn path(&self) -> &Path {
        self.directory.path()
    }

    fn url(&self) -> GitRemoteUrl {
        GitRemoteUrl::from(forward_slashed(self.path()))
    }

    fn commit(&self, files: &[(&str, &str)]) -> GitCommit {
        for (relative, contents) in files {
            let path = self.path().join(relative);
            fs::create_dir_all(path.parent().expect("a file sits in a directory"))
                .expect("the file's directory is creatable");
            fs::write(path, contents).expect("the file is writable");
        }
        git(self.path(), &["add", "--all"]);
        git(self.path(), &["commit", "--quiet", "--message", "a change"]);
        head_of(self.path())
    }

    fn tag_annotated(&self, name: &str) {
        git(self.path(), &["tag", "--annotate", name, "--message", name]);
    }
}

struct Machine {
    directory: TempDir,
}

impl Machine {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().expect("a directory for the machine"),
        }
    }

    fn locations(&self) -> DartLocations {
        DartLocations {
            install_directory: self.directory.path().join("Dart").join("install"),
            pub_cache_directory: self.directory.path().join("Pub").join("Cache"),
        }
    }

    fn mirror(&self, origin: &Origin, directory_name: &str) -> PathBuf {
        let mirrors = self.locations().mirrors();
        fs::create_dir_all(&mirrors).expect("the mirrors directory is creatable");
        let url = forward_slashed(origin.path());
        git(
            &mirrors,
            &["clone", "--quiet", "--mirror", url.as_str(), directory_name],
        );
        mirrors.join(directory_name)
    }

    fn bundle(&self, commit: &GitCommit, lock: &str) {
        self.bundle_declaring(commit, lock, DECLARING_TWO_EXECUTABLES);
        for executable in EXECUTABLES {
            self.shim(executable);
        }
    }

    fn bundle_declaring(&self, commit: &GitCommit, lock: &str, pubspec: &str) -> PathBuf {
        let bundle = self
            .locations()
            .bundles_of(&DartPackageName::from(PACKAGE))
            .join(commit.as_str());
        fs::create_dir_all(&bundle).expect("the bundle directory is creatable");
        fs::write(bundle.join("pubspec.lock"), lock).expect("the lock is writable");
        fs::write(bundle.join("pubspec.yaml"), pubspec).expect("the pubspec is writable");
        bundle
    }

    fn shim(&self, executable: &str) {
        let shim = self.locations().shim_of(executable);
        fs::create_dir_all(shim.parent().expect("a shim sits in a directory"))
            .expect("the bin directory is creatable");
        fs::write(shim, "@ECHO OFF\r\n").expect("the shim is writable");
    }

    fn remove_shim(&self, executable: &str) {
        fs::remove_file(self.locations().shim_of(executable)).expect("the shim is removable");
    }

    fn read_through_git(&self, package: &DartPackage) -> Result<DartReading, DartReadFailure> {
        let mirrors = dart::mirrors(&self.locations()).expect("the pub cache lists");
        dart::read(
            &self.locations(),
            package,
            &mirrors,
            &MirrorsAskedOfGit {
                report: Reporting::opening(RunKind::Plan).report(),
            },
        )
    }

    fn read_from_files(&self) -> Result<DartReading, DartReadFailure> {
        self.read_holding(vec![], "main", &NeverAsked)
    }

    fn read_holding(
        &self,
        copies: Vec<(PathBuf, Result<Option<GitRemoteUrl>, Unreadable>)>,
        reference: &str,
        asked: &impl PubMirrors,
    ) -> Result<DartReading, DartReadFailure> {
        dart::read(
            &self.locations(),
            &declared(elsewhere(), reference),
            &DartMirrors::of(self.locations().mirrors(), copies),
            asked,
        )
    }

    fn installed_at(commit: &GitCommit) -> Self {
        let machine = Self::new();
        machine.bundle(commit, &lock_installing(&elsewhere(), commit));
        machine
    }
}

fn a_copy() -> (PathBuf, Result<Option<GitRemoteUrl>, Unreadable>) {
    (PathBuf::from("findings-0a1b2c"), Ok(Some(elsewhere())))
}

fn an_unreadable_mirror() -> (PathBuf, Result<Option<GitRemoteUrl>, Unreadable>) {
    let mirror = PathBuf::from("a_broken-000000");
    let unreadable = Unreadable::Repository {
        holding: mirror.clone(),
        fault: RepositoryFault::OwnedByAnotherUser,
    };
    (mirror, Err(unreadable))
}

fn elsewhere() -> GitRemoteUrl {
    GitRemoteUrl::from("https://example.invalid/findings.git")
}

fn a_commit(digit: char) -> GitCommit {
    GitCommit::try_from(digit.to_string().repeat(40).as_str()).expect("40 hexadecimal digits")
}

fn lock_installing(url: &GitRemoteUrl, commit: &GitCommit) -> String {
    format!(
        "# Generated by pub\n\
         packages:\n\
         \x20 {PACKAGE}:\n\
         \x20   dependency: \"direct main\"\n\
         \x20   description:\n\
         \x20     path: \"{SUBDIRECTORY}\"\n\
         \x20     ref: main\n\
         \x20     resolved-ref: \"{commit}\"\n\
         \x20     url: \"{url}\"\n\
         \x20   source: git\n\
         \x20   version: \"1.0.0\"\n\
         \x20 args:\n\
         \x20   dependency: transitive\n\
         \x20   description:\n\
         \x20     name: args\n\
         \x20     sha256: \"0d1b6e2c9a8f7e6d5c4b3a291807f6e5d4c3b2a1908f7e6d5c4b3a2918070605\"\n\
         \x20     url: \"https://pub.dev\"\n\
         \x20   source: hosted\n\
         \x20   version: \"2.5.0\"\n\
         sdks:\n\
         \x20 dart: \">=3.5.0 <4.0.0\"\n"
    )
}

fn declared(url: GitRemoteUrl, reference: &str) -> DartPackage {
    DartPackage {
        name: DartPackageName::from(PACKAGE),
        source: DartSource::Git {
            url,
            path: RepositorySubdirectory::from(SUBDIRECTORY),
            reference: DartReference::from(reference),
        },
    }
}

fn the_package_alone() -> Origin {
    Origin::holding(&[
        (
            &format!("{SUBDIRECTORY}/pubspec.yaml"),
            "name: coderabbit_findings\n",
        ),
        ("README.md", "the first readme\n"),
    ])
}

#[test]
fn a_package_is_judged_by_its_directory_at_what_its_own_origin_names_from_a_hook_of_another() {
    let scenario = async || {
        let origin = the_package_alone();
        let installed = head_of(origin.path());
        origin.tag_annotated("v1.0.0");
        let another = Origin::holding(&[("README.md", "another repository\n")]);
        let machine = Machine::new();
        let broken = machine.mirror(&another, "a_broken-000000");
        fs::write(broken.join("config"), "[remote \"origin\"\n").expect("the mirror is writable");
        machine.mirror(&another, "a_decoy-000000");
        machine.bundle(&installed, &lock_installing(&origin.url(), &installed));
        machine.mirror(&origin, "coderabbit_findings-0a1b2c");
        let read = |reference| {
            machine
                .read_through_git(&declared(origin.url(), reference))
                .expect("it is read")
        };

        let at_an_annotated_tag = read("v1.0.0");
        origin.commit(&[("README.md", "a later readme\n")]);
        let its_directory_unchanged = read("main");
        let desired = origin.commit(&[(
            &format!("{SUBDIRECTORY}/lib/findings.dart"),
            "void main() {}\n",
        )]);
        let its_directory_changed = read("main");

        assert_eq!(
            [
                at_an_annotated_tag,
                its_directory_unchanged,
                its_directory_changed
            ],
            [
                DartReading::Current,
                DartReading::Current,
                DartReading::Drifted(DartDrift::AtAnotherCommit { installed, desired }),
            ]
        );
    };
    let Some(apart) = process_of_its_own::running(
        "dart_installation::a_package_is_judged_by_its_directory_at_what_its_own_origin_names_from_a_hook_of_another",
        scenario,
    ) else {
        return;
    };
    let hooked = a_repository(&mut seeding::seeding!());

    apart
        .with("GIT_DIR", hooked.path().join(".git"))
        .with("GIT_WORK_TREE", hooked.path())
        .succeeds();
}

#[test]
fn a_package_installed_from_the_commit_its_branch_names_is_current_with_nothing_fetched() {
    let machine = Machine::installed_at(&a_commit('a'));

    let reading =
        machine.read_holding(vec![a_copy()], "main", &Listing::of_main_at(&a_commit('a')));

    assert_eq!(reading.expect("it is read"), DartReading::Current);
}

#[test]
fn a_package_kept_at_one_commit_and_installed_from_another_has_drifted_with_git_unasked() {
    let machine = Machine::installed_at(&a_commit('a'));

    let reading = machine.read_holding(vec![a_copy()], a_commit('b').as_str(), &NeverAsked);

    assert_eq!(
        reading.expect("it is read"),
        DartReading::Drifted(DartDrift::AtAnotherCommit {
            installed: a_commit('a'),
            desired: a_commit('b'),
        })
    );
}

fn refusal_of(asked: Listing) -> DartReadFailure {
    Machine::installed_at(&a_commit('a'))
        .read_holding(vec![a_copy()], "main", &asked)
        .expect_err("the origin refuses")
}

#[test]
fn an_origin_that_refuses_to_be_listed_is_named_with_what_git_said() {
    let unlisted = refusal_of(Listing(Err(refused())));

    let DartReadFailure::OriginUnlisted { failure, url, .. } = unlisted else {
        panic!("{unlisted:?}");
    };
    assert_eq!(
        (failure.standard_error.as_str(), url),
        ("the remote end hung up", elsewhere())
    );
}

#[test]
fn an_origin_that_refuses_a_fetch_is_named_with_what_git_said() {
    let unfetched = refusal_of(Listing::of_main_at(&a_commit('b')));

    let DartReadFailure::OriginUnfetched { failure, url, .. } = unfetched else {
        panic!("{unfetched:?}");
    };
    assert_eq!(
        (failure.standard_error.as_str(), url),
        ("the remote end hung up", elsewhere())
    );
}

#[test]
fn a_bundle_without_a_copy_of_its_repository_in_the_pub_cache_has_drifted() {
    let machine = Machine::installed_at(&a_commit('a'));

    assert_eq!(
        machine.read_from_files().unwrap(),
        DartReading::Drifted(DartDrift::NoMirror)
    );
}

#[test]
fn a_mirror_that_cannot_be_read_is_named_when_no_other_is_a_copy_of_the_repository() {
    let machine = Machine::installed_at(&a_commit('a'));

    let reading = machine.read_holding(vec![an_unreadable_mirror()], "main", &NeverAsked);

    let Err(DartReadFailure::MirrorUnread(UnreadMirror { mirror, .. })) = reading else {
        panic!("expected the mirror to be unreadable, got {reading:?}");
    };
    assert_eq!(mirror, an_unreadable_mirror().0);
}

#[test]
fn an_unrelated_mirror_that_cannot_be_read_blocks_no_package() {
    let machine = Machine::installed_at(&a_commit('a'));

    let reading = machine.read_holding(
        vec![an_unreadable_mirror(), a_copy()],
        "main",
        &Listing::of_main_at(&a_commit('a')),
    );

    assert_eq!(reading.expect("it is read"), DartReading::Current);
}

#[test]
fn a_package_dart_has_no_bundle_of_has_drifted() {
    assert_eq!(
        Machine::new().read_from_files().unwrap(),
        DartReading::Drifted(DartDrift::NoBundle)
    );
}

#[test]
fn a_package_dart_holds_two_bundles_of_has_drifted() {
    let machine = Machine::new();
    for digit in ['a', 'b'] {
        machine.bundle(
            &a_commit(digit),
            &lock_installing(&elsewhere(), &a_commit(digit)),
        );
    }

    assert_eq!(
        machine.read_from_files().unwrap(),
        DartReading::Drifted(DartDrift::SeveralBundles(2))
    );
}

#[test]
fn a_bundle_installed_from_another_repository_has_drifted() {
    let machine = Machine::new();
    let another = GitRemoteUrl::from("https://example.invalid/another.git");
    machine.bundle(&a_commit('a'), &lock_installing(&another, &a_commit('a')));

    assert_eq!(
        machine.read_from_files().unwrap(),
        DartReading::Drifted(DartDrift::InstalledFromElsewhere(OtherSource::Git {
            url: another,
            path: RepositorySubdirectory::from(SUBDIRECTORY),
        }))
    );
}

#[test]
fn a_bundle_whose_lock_cannot_be_read_is_unassessable_rather_than_drifted() {
    let machine = Machine::new();
    machine.bundle(&a_commit('a'), "packages: [unclosed\n");

    let refusal = machine.read_from_files().unwrap_err();

    let DartReadFailure::LockUnparsed { .. } = refusal else {
        panic!("{refusal:?}");
    };
}

#[test]
fn a_bundle_whose_lock_holds_no_entry_for_the_package_is_unassessable() {
    let machine = Machine::new();
    machine.bundle(
        &a_commit('a'),
        "packages: {}\nsdks:\n  dart: \">=3.5.0 <4.0.0\"\n",
    );

    let refusal = machine.read_from_files().unwrap_err();

    let DartReadFailure::LockHoldsNoEntry { package, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert_eq!(package, DartPackageName::from(PACKAGE));
}

#[test]
fn a_package_missing_the_shim_of_one_executable_it_declares_has_drifted_naming_it() {
    let machine = Machine::new();
    machine.bundle(
        &a_commit('a'),
        &lock_installing(&elsewhere(), &a_commit('a')),
    );
    machine.remove_shim("findings-server");

    assert_eq!(
        machine.read_from_files().unwrap(),
        DartReading::Drifted(DartDrift::MissingShims(vec!["findings-server".to_owned()]))
    );
}

#[test]
fn a_package_declaring_no_executables_needs_a_shim_for_each_executable_its_bundle_compiled() {
    let machine = Machine::new();
    let bundle = machine.bundle_declaring(
        &a_commit('a'),
        &lock_installing(&elsewhere(), &a_commit('a')),
        "name: coderabbit_findings\nversion: 1.0.0\n",
    );
    let compiled = bundle.join("bundle").join("bin");
    fs::create_dir_all(&compiled).expect("the compiled directory is creatable");
    fs::write(
        compiled.join(format!("findings{}", std::env::consts::EXE_SUFFIX)),
        "",
    )
    .expect("the compiled executable is writable");

    assert_eq!(
        machine.read_from_files().unwrap(),
        DartReading::Drifted(DartDrift::MissingShims(vec!["findings".to_owned()]))
    );
}
