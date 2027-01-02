use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use child_answer::ask;
use child_answer::git_environment::git_command;
use git_names::{Commit, RemoteName};
use seeding::rand::RngExt;
use seeding::{Seeding, a_file_name, letters};
use tempfile::TempDir;

pub mod process_of_its_own;

pub const DEFAULT_BRANCH: &str = "main";

const NO_USER_CONFIGURATION: [(&str, &str); 2] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
];

/// Git in a directory, shut off from the user's configuration and from the variables a git hook
/// exports, for a test that reads how git exits.
///
/// ```
/// let mut seeding = seeding::seeding!();
/// let repository = git_seeding::a_repository(&mut seeding);
///
/// let asked = git_seeding::isolated_git(repository.path(), &["rev-parse", "--verify", "HEAD"])
///     .output()
///     .expect("git runs");
///
/// assert!(!asked.status.success());
/// ```
pub fn isolated_git(directory: &Path, arguments: &[&str]) -> Command {
    let mut command = git_command();
    command
        .arg("-C")
        .arg(directory)
        .args(arguments)
        .envs(NO_USER_CONFIGURATION);
    command
}

#[track_caller]
pub fn git(directory: &Path, arguments: &[&str]) -> String {
    git_in_environment(directory, arguments, &[])
}

#[track_caller]
fn git_in_environment(
    directory: &Path,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> String {
    let answered = ask(isolated_git(directory, arguments).envs(environment.iter().copied()))
        .unwrap_or_else(|cause| panic!("git {arguments:?} could not be run: {cause}"));
    assert!(
        answered.status.success(),
        "git {arguments:?} in {} failed: {}",
        directory.display(),
        String::from_utf8_lossy(&answered.stderr)
    );
    String::from_utf8(answered.stdout)
        .expect("git speaks text")
        .trim()
        .to_owned()
}

#[track_caller]
pub fn head_of(directory: &Path) -> Commit {
    Commit::try_from(git(directory, &["rev-parse", "HEAD"])).expect("git names a full commit")
}

pub fn word(seeding: &mut Seeding) -> String {
    let length = seeding.random_range(1..=12);
    letters(seeding, length)
}

pub fn initialised(seeding: &mut Seeding, directory: &Path) {
    std::fs::create_dir_all(directory).expect("a directory to initialise");
    git(
        directory,
        &["init", "--quiet", "--initial-branch", DEFAULT_BRANCH],
    );
    with_a_committer(seeding, directory);
}

pub fn a_repository(seeding: &mut Seeding) -> TempDir {
    let scratch = TempDir::new().expect("a scratch directory");
    initialised(seeding, scratch.path());
    scratch
}

pub fn a_committed_repository(seeding: &mut Seeding) -> TempDir {
    let repository = a_repository(seeding);
    a_commit(seeding).made_in(repository.path());
    repository
}

fn with_a_committer(seeding: &mut Seeding, directory: &Path) {
    let name = word(seeding);
    git(directory, &["config", "user.name", &name]);
    git(
        directory,
        &["config", "user.email", &format!("{name}@example.invalid")],
    );
    git(directory, &["config", "commit.gpgsign", "false"]);
}

enum Change {
    File { relative: String, contents: String },
    Nothing,
}

pub struct ACommit {
    change: Change,
    message: String,
    amends: bool,
    moment: Option<SystemTime>,
}

pub fn a_commit(seeding: &mut Seeding) -> ACommit {
    ACommit {
        change: Change::File {
            relative: format!("{}.txt", a_file_name(seeding)),
            contents: format!("{}\n", word(seeding)),
        },
        message: format!("chore: {}", word(seeding)),
        amends: false,
        moment: None,
    }
}

impl ACommit {
    pub fn touching(self, file: &str) -> Self {
        let contents = match self.change {
            Change::File { contents, .. } => contents,
            Change::Nothing => String::new(),
        };
        Self {
            change: Change::File {
                relative: file.to_owned(),
                contents,
            },
            ..self
        }
    }

    pub fn holding(self, file: &str, contents: &str) -> Self {
        Self {
            change: Change::File {
                relative: file.to_owned(),
                contents: contents.to_owned(),
            },
            ..self
        }
    }

    pub fn empty(self) -> Self {
        Self {
            change: Change::Nothing,
            ..self
        }
    }

    pub fn titled(self, message: &str) -> Self {
        Self {
            message: message.to_owned(),
            ..self
        }
    }

    pub fn amending(self) -> Self {
        Self {
            amends: true,
            ..self
        }
    }

    pub fn made_at(self, moment: SystemTime) -> Self {
        Self {
            moment: Some(moment),
            ..self
        }
    }

    #[track_caller]
    pub fn made_in(self, directory: &Path) -> Commit {
        let mut committing = vec!["commit", "--quiet", "--message", &self.message];
        match &self.change {
            Change::File { relative, contents } => {
                let path = directory.join(relative);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).expect("the file's directory");
                }
                std::fs::write(&path, contents).expect("the committed file");
                git(directory, &["add", "--", relative]);
            }
            Change::Nothing => committing.push("--allow-empty"),
        }
        if self.amends {
            committing.push("--amend");
        }
        let dated = self.moment.map(git_date);
        let environment: Vec<(&str, &str)> = dated
            .iter()
            .flat_map(|date| {
                [
                    ("GIT_AUTHOR_DATE", date.as_str()),
                    ("GIT_COMMITTER_DATE", date.as_str()),
                ]
            })
            .collect();
        git_in_environment(directory, &committing, &environment);
        head_of(directory)
    }
}

fn git_date(moment: SystemTime) -> String {
    let seconds = moment
        .duration_since(UNIX_EPOCH)
        .expect("a moment after the epoch")
        .as_secs();
    format!("@{seconds} +0000")
}

pub struct ClonedRepository {
    scratch: TempDir,
    origin: PathBuf,
    clone: PathBuf,
}

pub fn a_repository_cloned_from_a_bare_origin(seeding: &mut Seeding) -> ClonedRepository {
    let scratch = TempDir::new().expect("a scratch directory");
    let origin = scratch.path().join(RemoteName::origin().as_str());
    let clone = scratch.path().join("clone");
    a_bare_origin_and_its_clone(seeding, &origin, &clone);
    ClonedRepository {
        scratch,
        origin,
        clone,
    }
}

pub fn a_bare_origin_and_its_clone(seeding: &mut Seeding, origin: &Path, clone: &Path) {
    a_bare_repository(origin);
    a_clone_of(seeding, origin, clone);
    a_commit(seeding).made_in(clone);
    let remote = RemoteName::origin();
    git(clone, &["push", "--quiet", remote.as_str(), DEFAULT_BRANCH]);
    git(
        clone,
        &["remote", "set-head", remote.as_str(), DEFAULT_BRANCH],
    );
}

pub fn a_bare_repository(directory: &Path) {
    std::fs::create_dir_all(directory).expect("a bare repository's directory");
    git(
        directory,
        &[
            "init",
            "--quiet",
            "--bare",
            "--initial-branch",
            DEFAULT_BRANCH,
        ],
    );
}

pub fn a_clone_of(seeding: &mut Seeding, origin: &Path, clone: &Path) {
    std::fs::create_dir_all(clone).expect("a clone directory");
    git(clone, &["clone", "--quiet", &origin.to_string_lossy(), "."]);
    with_a_committer(seeding, clone);
}

pub fn file_url_of(directory: &Path) -> String {
    let spelled = directory.to_string_lossy().replace('\\', "/");
    match spelled.starts_with('/') {
        true => format!("file://{spelled}"),
        false => format!("file:///{spelled}"),
    }
}

/// Names `origin` in `clone` by the GitHub URL of `repository`, which git in `clone` rewrites
/// to the local bare `origin` and answers no credential for, so nothing reaches GitHub.
///
/// ```
/// let mut seeding = seeding::seeding!();
/// let cloned = git_seeding::a_repository_cloned_from_a_bare_origin(&mut seeding);
///
/// let url = git_seeding::addressed_on_github(cloned.path(), cloned.origin(), "owner/name");
///
/// assert_eq!(url, "https://github.com/owner/name.git");
/// let listed = git_seeding::git(cloned.path(), &["ls-remote", &url, "refs/heads/main"]);
/// assert!(listed.ends_with("refs/heads/main"), "{listed}");
/// ```
#[track_caller]
pub fn addressed_on_github(clone: &Path, origin: &Path, repository: &str) -> String {
    let url = format!("https://github.com/{repository}.git");
    git(clone, &["config", "credential.helper", ""]);
    git(
        clone,
        &[
            "config",
            &format!("url.{}.insteadOf", file_url_of(origin)),
            &url,
        ],
    );
    git(
        clone,
        &["remote", "set-url", RemoteName::origin().as_str(), &url],
    );
    url
}

impl ClonedRepository {
    pub fn path(&self) -> &Path {
        &self.clone
    }

    pub fn origin(&self) -> &Path {
        &self.origin
    }

    pub fn scratch(&self) -> &Path {
        self.scratch.path()
    }
}
