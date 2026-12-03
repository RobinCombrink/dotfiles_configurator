---
status: accepted
---

# Every binary of a workspace taking build-stamp reports the build it was made from

Every binary of a workspace that takes `build-stamp` answers `--version` with `<name> <commit>`,
the commit it was built from: its crate's build script calls `build_stamp::emit()`, and its
command line spells `version = build_stamp::commit!()`. A crate that produces no binary is exempt,
because there is nothing installed to ask.

This re-records the dotfiles repository's [ADR
0049](https://github.com/RobinCombrink/dotfiles/blob/3014e0b0004e40baf25209c0d67133299f3d6b1c/docs/adr/0049-every-binary-reports-the-build-it-was-made-from.md),
which moved here with `build-stamp`. That a given workspace's binaries all take the stamp is that
workspace's own rule, held by its own test, since `build-stamp` sees only the crate whose build
script calls it.

The version a crate declares cannot answer which build it is. A workspace member is installed from
a git revision rather than from a release, so `CARGO_PKG_VERSION` reads the same for every build
ever made and distinguishes nothing. A number nobody bumps is worse than no number: it reads as an
answer.

The stamp is therefore taken from the repository at build time, by the build script asking git.
Measured 2026-08-09: `git rev-parse HEAD`, run from the crate subdirectory a build script runs in
inside a cargo git checkout, returns that checkout's commit, and `.git` there is a directory rather
than a gitlink. The commit is reachable under `cargo install --git`, which is how members are
installed, and not only from a working tree. Which commit the stamp names is
[ADR 0050](0050-a-stamp-is-the-newest-commit-its-build-closure-touched.md).

## Considered options

- **A generation declared by hand in each crate and bumped on release.** Needs no build script and
  no git at build time. Rejected because nothing forces the bump: a build that forgot it reports
  the previous generation, and reports it as confidently as a correct one.
- **Compare modification times instead of identities.** Rejected because a timestamp is not an
  identity: a reinstall of the same revision moves it, a restored file moves it backwards, and two
  builds of one commit never agree.
- **Read cargo's install record.** Rejected because the record describes what was installed under a
  name, not what a given process is executing, and it has been observed to split into one entry per
  revision, at which point a reader must guess which entry is the running one. A binary that
  carries its own stamp is asked directly.

## Consequences

- **Every binary-bearing crate gains a build script**, which is surprising in a crate that needs no
  code generation and is the reason this is written down.
- **A build under no repository is stamped `unrecorded` rather than failing.** Failing would make a
  source tree with no history unbuildable to buy a guarantee that matters only where the binary is
  installed. The sentinel is refused wherever a revision is expected, so an absent stamp can never
  be read back as a commit and compared against one.
- **`unrecorded` is written only where the absence was established.** Git answering that there is no
  repository establishes it. Git answering with something that is not a commit, or not running at
  all, does not, and those builds fail instead, so a broken checkout never presents as an ordinary
  unversioned one. Git is therefore a build requirement of every workspace taking the stamp.
- **What reads the stamp is a separate decision.** Reporting a build is what this settles; in this
  repository [ADR 0040](0040-a-workspace-members-currency-is-read-from-the-build-its-binaries-report.md)
  reads it for a member's currency and
  [ADR 0046](0046-each-binary-is-its-own-record-of-the-commit-it-was-built-from.md) for where a
  binary came from.
