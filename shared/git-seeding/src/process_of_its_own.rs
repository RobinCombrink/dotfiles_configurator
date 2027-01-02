use std::env;
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use child_answer::ask;
use child_answer::git_environment::unredirected;
use tempfile::TempDir;

const MARK: &str = "A_TEST_PROCESS_OF_ITS_OWN";

pub struct ProcessOfItsOwn {
    command: Command,
    home: TempDir,
}

pub fn running(test: &str, scenario: impl FnOnce()) -> Option<ProcessOfItsOwn> {
    if env::var_os(MARK).is_some() {
        scenario();
        return None;
    }

    let home = TempDir::new().expect("a home nothing else uses");
    let mut command = unredirected(env::current_exe().expect("this test binary"));
    for (inherited, _) in env::vars_os() {
        if inherited.to_string_lossy().starts_with("GIT_") {
            command.env_remove(inherited);
        }
    }
    command
        .args(["--exact", "--nocapture", test])
        .env(MARK, "1")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.path().join("gitconfig"));
    Some(ProcessOfItsOwn { command, home })
}

impl ProcessOfItsOwn {
    pub fn home(&self) -> &Path {
        self.home.path()
    }

    pub fn with(mut self, name: &str, value: impl AsRef<OsStr>) -> Self {
        self.command.env(name, value);
        self
    }

    #[track_caller]
    pub fn succeeds(mut self) {
        let ran = ask(&mut self.command).expect("this test binary runs");

        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.succeeded() && said.contains("1 passed"),
            "{said}\n{}",
            ran.complaint()
        );
    }
}
