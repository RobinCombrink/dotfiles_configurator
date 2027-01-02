---
status: accepted
---

# A workspace builds in one directory and its built members are placed

Each declared workspace's repository has two directories in the build cache, kept from one apply to
the next: `<repository>-source`, a worktree of its local clone moved to the revision being built, and
`<repository>`, the target directory cargo builds it into. An apply's one build of a workspace's
changed members runs there, so cargo rebuilds what changed since the build before. A member that
build produced is installed by placing its binaries from `<repository>/release` onto cargo's bin
directory, as [ADR 0022](0022-a-binary-is-displaced-never-the-process-holding-it.md) places any
binary, and no `cargo install` runs for it. A workspace naming a profile builds into the directory
cargo gives that profile: one named after the profile for a custom one and for `release`, while cargo's
other built-in profiles share `debug` and `release`. Its members are placed from the paths cargo reports,
so nothing rests on that directory's name.

A workspace of a checkout has the same pair, named by the checkout's directory: `<directory>-source`,
a worktree of the checkout's repository, and `<directory>`. The checkout itself is never built in, and
its branch and files are left as they were.

A target directory per revision made every apply a from-scratch release build of each changed crate.
Measured 2026-12-12 on one Windows 11 machine with other builds running, for one crate: 157.7 s cold,
20.6 s after a one-line edit. Installing each built member with `cargo install` then took most of an
apply that had already built it: in the run logs of 2026-12-28 and 2026-12-29 one apply spent 1780 s
of its 2234 s installing members one at a time.

**The worktree is moved, never recreated.** `git checkout --detach <revision>` rewrites only the files
the revision changes, so the others keep the modification times cargo compares. A worktree git lists
any change in, or a directory that is no worktree of this clone, one an earlier or another clone left
included, is removed and added afresh, and that build is cold. Any other failure of git, an index
another git holds or a worktree that cannot be read, fails that build naming the cause, and the
worktree stays with what it built. The worktree is locked as `git worktree lock` locks one, so nothing that reaps unlocked worktrees takes it.

**A binary is placed only where this build's own messages name it.** The target directory outlives the
build, so it still holds an earlier revision's binary of a member that no longer compiles. Cargo's
JSON messages name each executable the build produced or found fresh; a member is placed when every
binary its workspace reading names is among them, under that member's own package. Any other member
has a `cargo install` of its own.

**An install of its own builds from the same source into the same directory.** It runs
`cargo install --locked --no-track --root <staging> --path <repository>-source/<member directory>`
with `<repository>` as its target directory and the workspace's `--profile` where it names one, so it
reuses what the build made, and its binaries are placed from staging. The worktree is
first put at the member's revision of the member's own clone, by the same move the build makes, so an
install after a build that never moved it, or after another clone of the same name took it, still
builds the right commit. A worktree that cannot be put there fails that install, naming why. No
directory is named by a revision: that was for an install from a git source, which cargo fingerprints
by its relative path, so out of a shared target directory it installs an earlier revision's binary and
reports success, a fault open in cargo whose proposed fix was closed unmerged on 2026-05-31. The
worktree holds path sources, which cargo fingerprints by their files' modification times.

**One apply runs at a time.** An apply holds an operating-system lock on `apply.lock` in the tool
directory for its whole run, and a second one finding it held says so and exits 2 without applying.
Two applies would otherwise move the one worktree under each other's build.

This supersedes, for a member the build produced, the install command of
[ADR 0046](0046-each-binary-is-its-own-record-of-the-commit-it-was-built-from.md) and
[ADR 0057](0057-members-install-from-the-builds-local-clone.md), and the one the dotfiles
repository's own ADR 0007 records for its crates. The stamp each binary carries and the fingerprint
its currency is judged by are unchanged. It also settles where ADR 0057's build worktree is: that
worktree is `<repository>-source` rather than one per revision, and it stays at the revision built
until a later build moves it, so it outlasts every install made from it.

## Considered options

- **One target directory per revision.** Rejected: nothing is ever reused between two revisions,
  which is the whole cost.
- **A directory its revision names for an install of its own.** Rejected once that install builds from
  the worktree: the cargo fault above is not reachable from a path source, and the install would be a
  cold build of what the shared directory already holds.
- **Placing whatever `<repository>/release` holds once the build ends.** Rejected: `--keep-going`
  leaves the members that compiled worth placing when another failed, and the directory cannot say
  which those are.
- **A worktree made for each build and removed after it.** Rejected: every file is then newer than the
  target directory, and cargo rebuilds every member.
- **A compiler cache.** Rejected while one directory per repository removes the measured cost: it adds
  a program to install and a cache to bound.

## Consequences

- **The build cache holds one worktree and one target directory per declared workspace**, kept
  whether or not the apply builds it, and reaped once no configuration declares it. The reap
  removes every other directory, one an earlier release named by a revision among them.
- **Two declared workspaces whose directories share a name share the pair**: clones sitting in
  different estate roots, or a clone and a checkout. A build or an install that finds the other
  clone's worktree there replaces it with its own and is cold.
- **Members built together share one feature resolution.** Cargo unifies the features of the members
  it builds in one command, where an install resolves its member alone.
- **A member is built under its workspace's own cargo configuration**, since the build and each
  install run in the worktree.
