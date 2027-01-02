use {
    std::{
        env,
        ffi::OsStr,
        path::{Path, PathBuf},
        process::Command,
    },
    tempfile::TempDir,
};

const MARK: &str = "A_TEST_PROCESS_OF_ITS_OWN";

pub struct ProcessOfItsOwn {
    command: Command,
    _home: TempDir,
}

pub fn running(test: &str, scenario: impl AsyncFnOnce()) -> Option<ProcessOfItsOwn> {
    if env::var_os(MARK).is_some() {
        tokio::runtime::Runtime::new()
            .expect("a runtime")
            .block_on(scenario());
        return None;
    }

    let home = tempfile::tempdir().expect("a home nothing else uses");
    let mut command = Command::new(env::current_exe().expect("this test binary"));
    for (inherited, _) in env::vars_os() {
        if inherited.to_string_lossy().starts_with("GIT_") {
            command.env_remove(inherited);
        }
    }
    command
        .args(["--exact", "--nocapture", test])
        .env(MARK, "1")
        .env("RUSTUP_HOME", toolchains())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("CARGO_HOME", home.path().join("cargo"))
        .env("CARGO_TERM_COLOR", "never")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.path().join("gitconfig"));
    Some(ProcessOfItsOwn {
        command,
        _home: home,
    })
}

fn toolchains() -> PathBuf {
    let beneath = |home: &str| env::var_os(home).map(|home| Path::new(&home).join(".rustup"));
    env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| beneath("USERPROFILE"))
        .or_else(|| beneath("HOME"))
        .expect("a home holding the toolchains")
}

impl ProcessOfItsOwn {
    pub fn with(mut self, name: &str, value: impl AsRef<OsStr>) -> Self {
        self.command.env(name, value);
        self
    }

    #[track_caller]
    pub fn succeeds(mut self) {
        let ran = self.command.output().expect("this test binary runs");

        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && said.contains("1 passed"),
            "{said}\n{}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}
