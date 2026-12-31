# build-stamp

Stamps the commit a binary was built from into the binary, so the build a process is running can
be told from the build the machine holds.

Design: [ADR 0049](../../docs/adr/0049-every-binary-of-a-workspace-taking-build-stamp-reports-its-build.md),
and [ADR 0050](../../docs/adr/0050-a-stamp-is-the-newest-commit-its-build-closure-touched.md) for
what the stamp is read from, with **installed build**, **running build** and **terminating event** defined in the
`GLOSSARY.md` beside this README.

## Using it

Two sides, and a crate that reports its build uses both. As a build dependency, in `build.rs`:

```rust
fn main() {
    build_stamp::emit();
}
```

As an ordinary dependency, wherever the stamp is reported — for a `clap` command, that is the
`version` attribute:

```rust
#[derive(Parser)]
#[command(version = build_stamp::commit!())]
struct Arguments {}
```

`emit` prints what `directives` answers for `CARGO_MANIFEST_DIR`: the stamp, the paths to watch
and any warning, as a value a caller can inspect without a build script.

`directives` places the crate with `git rev-parse --show-toplevel --show-prefix`, run from the
directory cargo runs the build script in, which is the crate's own. The top level is the
workspace root, so a crate anywhere below it is stamped without needing to say where the root
is.

## What it is stamped from

The newest commit that changed the crate's build closure: `git log -1 --format=%H` over the
crate's own directory, every directory its normal and build path dependencies reach
transitively, the workspace's `Cargo.lock` and root `Cargo.toml`. The closure is `cargo-workspace`'s
`closure::<Build>`, from the workspace model loaded out of the working tree being built. Where that
closure reaches a package outside the workspace that inherits from a workspace of its own, that
workspace's `Cargo.toml` is stamped from too. A
workspace rooted below the repository's top level is stamped from paths beneath that root. A commit touching
nothing in that set leaves the stamp where it was, so two builds carrying one stamp were built
from the same closure.

The path set covers the configurator's `Fingerprint` by construction: the lock and root manifest
are in it whatever the closure holds, which is why a change to `Cargo.lock` alone, such as a moved
dependency pin, restamps every crate, and the manifest a reached package inherits from is in it
with that package.

A closure that cannot be derived fails the build with the model's own load refusal, which names
the manifest or directory it could not read: no workspace root above the crate, or a manifest that
is absent, unreadable or unparsable. A manifest stating an edition other than the one
`cargo-workspace` supports, or using a layout it does not support, fails the build the same way,
naming that manifest. A lock that is out of date or does not parse fails no build,
since the closure does not read it. A crate the workspace does not hold as a member, or a
workspace rooted above the checkout git reads, fails the same way.
There is no fallback to the repository's `HEAD`.

The commit is reachable under `cargo install --git`, not only from a working tree. Measured
2026-08-09: `git rev-parse HEAD`, run from the crate subdirectory a build script
runs in inside a cargo git checkout
(`~/.cargo/git/checkouts/<repository>-7476800c28361a7e/b1e0c67/<crate directory>`), returns
`b1e0c6787928148c87dbdd0ce9855b5a60d8d532`, and `.git` there is a directory rather than a gitlink.

Git is asked through `child-answer`, which clears the repository-redirecting variables and says
why; without that clearing, a build invoked from inside a hook stamps the crate with whichever
repository owned the hook.

## When there is no commit to read

A build under no repository at all, or in one where no commit has touched the stamped paths, is
stamped `unrecorded` rather than failing. `Commit`, which is `git-names`' commit re-exported
here, refuses that sentinel, so an unstamped build can never be read back as a revision and
compared against one — the absence stays an absence instead of becoming a mismatch.

Git answering `log -1 --format=%H` with something that is not a commit is the second case and
fails the build. There is no repository to read, and there is a repository answering nonsense;
stamping the second `unrecorded` would present a broken checkout as an ordinary unversioned one.

Git not being runnable at all — absent from `PATH`, or refusing to spawn — is the third case, and
it fails the build too. Nothing was read, so whether the tree has a repository is unknown, and
`unrecorded` would assert an absence that was never established: a build from a full checkout in
an image without git would report having come from nowhere. The cost is that such an image
cannot build a workspace taking the stamp until git is installed there, which is the loud failure the silent
wrong answer was hiding.

## Keeping the stamp current

The build script asks cargo to re-run it only when one of the stamped paths changes, never on
`HEAD` or a branch ref, so a commit touching nothing in a crate's closure rebuilds no stamped
crate. Watching `HEAD` instead, an empty commit rebuilt all 26 crates with a `build.rs`: 37.9 s
wall, Linux container, 2026-10-11.

The trade is a `target/` build of uncommitted edits: the edit re-runs the script while the stamp
is still the previous closure commit, and committing it changes no watched file, so that build
keeps the older stamp until the closure next changes. It errs toward a stamp older than the
build, which reads as a mismatch and a reinstall — the safe direction, since the comparison acts
on mismatches and never on agreement. `cargo install --git <rev>` always builds fresh.

## Nobody has to remember it

That every binary of a workspace takes the stamp is that workspace's own rule, held by its own
test, since this crate sees only the crate whose build script calls it. The test reads
`cargo metadata --no-deps` and judges the workspace rather than a list: a package with a `bin`
target must also have a `custom-build` target, and every `bin` target's own source must spell
`version = build_stamp::commit!()`.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
