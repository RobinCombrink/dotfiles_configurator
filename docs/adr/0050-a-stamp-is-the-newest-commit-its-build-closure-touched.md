---
status: accepted
---

# A stamp is the newest commit its build closure touched

A stamped binary's stamp is the newest commit that changed its build closure, `Cargo.lock` or the
root `Cargo.toml`: `git log -1 --format=%H` over those paths. The closure is the crate's own
directory and every directory its normal and build path dependencies reach transitively, as
`cargo-workspace`'s workspace model derives it with `closure::<Build>` from the manifests in the
working tree being built, and the manifest of the workspace that a package reached outside this one
inherits from.
The build script asks cargo to re-run only when one of those paths changes, never on `HEAD` or a
branch ref.

The repository's commit moved every stamp on every commit, and a build script watching `HEAD`
re-ran for all of them: in one stamped workspace an empty commit rebuilt all 26 crates with a
`build.rs`, 37.9 s wall, in a Linux container on 2026-10-11. A stamp that moves only with the
closure rebuilds nothing on a commit outside it, and still answers whether two builds are the same
build, since two builds of one closure commit compile the same sources against the same lock.

## Considered options

- **The repository's commit.** Simplest, and the comparison it serves already tolerates
  over-sensitivity. Rejected because the cost is not the comparison but the rebuild: every commit
  re-runs every stamped crate's build script and recompiles it.
- **Derive the closure in build-stamp itself, or from `cargo metadata`.** Rejected because
  `cargo-workspace`'s workspace model owns closure derivation, and a second derivation would drift
  from it.
- **Fall back to `HEAD` where the closure cannot be derived.** Rejected because a fallback turns an
  unreadable or refused manifest into a plausible stamp, which is the silent wrong answer
  [ADR 0049](0049-every-binary-of-a-workspace-taking-build-stamp-reports-its-build.md)'s no-commit
  cases already refuse. The build fails naming the manifest.

## Consequences

- **The path set covers `cargo-workspace`'s `Fingerprint` by construction.** The lock and the root
  manifest are in every stamp's paths, and so is each manifest `Workspace::inherited_from` answers
  for a package the closure reaches. A workspace takes `cargo-workspace`, which holds the
  derivation, through its lock, so a move of that pin changes only `Cargo.lock` and restamps every
  crate. A member's currency keeps
  comparing its `Fingerprint` at the stamped commit with the checkout's, as
  [ADR 0040](0040-a-workspace-members-currency-is-read-from-the-build-its-binaries-report.md) reads
  it.
- **The stamp stays a full commit hash**, and the three no-commit cases carry over: no repository,
  or no commit touching the paths, is stamped `unrecorded`; an answer that is not a commit fails the
  build; git that cannot run fails the build.
- **The workspace root is the one cargo finds for the crate**, which may lie below the
  repository's top level. build-stamp loads the workspace containing its manifest directory, places
  that root within the checkout with `git rev-parse --show-toplevel --show-prefix`, and stamps the
  paths beneath it. A root above the checkout fails the build.
- **A `target/` build of uncommitted edits keeps the previous closure commit after they are
  committed.** The edit re-runs the script while the closure's newest commit is still the old one,
  and committing changes no watched file. The stamp then reads older than the build, which errs
  toward a reinstall. An install builds a committed revision in a worktree of its own, so it
  carries no uncommitted edit.
- **build-stamp depends on `cargo-workspace`, `child-answer` and `git-names`**, so that git is
  spawned only through `child-answer`.
