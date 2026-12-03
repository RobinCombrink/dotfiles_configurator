#![cfg_attr(test, allow(clippy::disallowed_macros))]
use std::path::Path;

mod directives;

pub use directives::{Directives, Unstampable, directives};
pub use git_names::{Commit, NotACommit};

pub const COMMIT_KEY: &str = "BUILD_STAMP_COMMIT";

pub const UNRECORDED: &str = "unrecorded";

#[macro_export]
macro_rules! commit {
    () => {
        env!("BUILD_STAMP_COMMIT")
    };
}

pub fn emit() {
    let manifest_directory = std::env::var("CARGO_MANIFEST_DIR")
        .expect("cargo sets CARGO_MANIFEST_DIR for every build script it runs");
    let directives =
        directives(Path::new(&manifest_directory)).unwrap_or_else(|refusal| panic!("{refusal}"));
    for path in &directives.watched {
        println!("cargo::rerun-if-changed={}", path.display());
    }
    println!("{}", commit_directive(&directives.stamp));
}

fn commit_directive(stamp: &str) -> String {
    format!("cargo::rustc-env={COMMIT_KEY}={stamp}")
}

#[cfg(test)]
mod seeders;

#[cfg(test)]
mod tests;
