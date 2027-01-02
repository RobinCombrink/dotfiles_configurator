---
status: accepted
---

# The build stamps the released version

The committed manifest version is a placeholder — `0.0.0-dev`. CI asks `actions-release` for
the version it is about to cut, stamps that into `Cargo.toml` and `Cargo.lock` immediately
before the release build, and the binary carrying it becomes the release asset. Nothing is
written back to the repository.

The stamp is enough because nothing reads the manifest's version: this repository ships a
downloaded binary and has no Cargo-level consumers. It supersedes
[ADR 0002](0002-manifest-owns-the-released-version.md), which has the release write the version back
into the manifest.

## Considered options

- **Write the version back into the manifest.** Rejected on two grounds.
  - `@semantic-release/exec` and `@semantic-release/git`, which perform the write-back, are not
    bundled with semantic-release, and callers of the fleet workflow cannot add plugins.
  - A binary built before the release cannot carry its version. It compiles from the tree as checked
    out, so each release would hold a binary reporting the *previous* version.

  It also puts a release commit on `main` for every release.
- **Stamp from `git describe` in `build.rs`**: no authority over the number. The tag does not
  exist when the build runs, so the build would guess at the version the release will choose
  rather than being told it.
- **Accept the lag** — ship each release with the previous release's version embedded:
  rejected. It is the bug, not a mitigation of it.

## Consequences

- The manifest version in the repository is meaningless, and deliberately looks it. A binary
  that escaped without being stamped reports `0.0.0-dev`; the build fails if the stamped
  manifest or the built binary disagrees with the version it was given.
- The version is computed twice per release — once under `dry_run` to stamp, once for real to
  publish — from one set of release rules in the fleet's bundled config. This repo carries no
  `.releaserc`, so there is no second copy of that policy to drift.
- `cargo build --locked` is usable in the release build, because the stamp updates the manifest
  and the lockfile together.
- Because this repo ships as a downloaded binary, `--version` is the only way a person can
  identify what they are running. That is what makes any of this worth doing here.
