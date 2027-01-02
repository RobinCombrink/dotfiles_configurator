use {
    git_seeding::process_of_its_own::{self, ProcessOfItsOwn},
    std::{
        env,
        path::{Path, PathBuf},
    },
};

pub fn running(test: &str, scenario: impl AsyncFnOnce()) -> Option<ProcessOfItsOwn> {
    let apart = process_of_its_own::running(test, || {
        tokio::runtime::Runtime::new()
            .expect("a runtime")
            .block_on(scenario());
    })?;
    let cargo_home = apart.home().join("cargo");
    Some(
        apart
            .with("RUSTUP_HOME", toolchains())
            .with("CARGO_HOME", cargo_home)
            .with("CARGO_TERM_COLOR", "never"),
    )
}

fn toolchains() -> PathBuf {
    let beneath = |home: &str| env::var_os(home).map(|home| Path::new(&home).join(".rustup"));
    env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| beneath("USERPROFILE"))
        .or_else(|| beneath("HOME"))
        .expect("a home holding the toolchains")
}
