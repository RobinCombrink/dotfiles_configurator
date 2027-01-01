---
status: accepted, its consequence for an installed commit the clone cannot resolve superseded by [ADR 0040](0040-a-workspace-members-currency-is-read-from-the-build-its-binaries-report.md)
---

# Workspace membership and revision are resolved, not declared

A cargo package built from a repository this configuration already has cloned declares the
workspace it belongs to. Which crates exist, and which revision each installs from, are read from
that workspace rather than written down beside it.

A declared revision is a copy of something the repository already holds — the crate's content —
and the copy rots. Measured on 2026-08-01 against four declared crates: two named content older
than the repository's own, and all four reported converged, because the comparison ran between
the declared revision and the installed one and never reached the repository at all. Comparing
the crate's content at the installed commit with the repository's, the subtree a fingerprint
hashes, would have caught it; this decision is that comparison existing.

Only a crate whose repository this configuration has cloned can be declared this way, because
only then is its revision derivable. A third-party crate from git cannot: nothing local answers
what its content should be, and installing whatever its default branch points at is not
reproducible. That case has no instances, so under ADR 0001 it stays a command until it earns a
kind, and the registry covers the ordinary way to install someone else's crate.

A workspace may also be that of the checkout a configuration is read from
([ADR 0051](0051-a-machine-applies-a-configuration-for-its-host.md)). It is read as a clone's is, at
the commit its checked-out branch's upstream names in the checkout, so an unpushed commit and an
uncommitted edit are never installed. It is known by the checkout's directory: the change set and every
failure call it `the cargo workspace at <directory>`. It names no owner, so it is no part of the
estate check and reaches GitHub for nothing.

## Considered options

- **One resource for the whole workspace**, reinstalling every member whenever any of them
  changes. Simpler, and it makes a new crate need no edit at all. Rejected on cost: an install
  builds a member from a clean checkout, and one member pulling an HTTP client stack measured 6m23s
  cold against 11s for one depending only on serde, serde_json and sha2, so an eleven-second
  change would drag six and a half minutes behind it on a pull. Per-crate fingerprints keep that
  granularity; membership is still resolved from the workspace, so adding a crate still needs no
  edit.
- **Keep the declared revision and report when it is stale.** Closes the gap between the decision
  and the code without removing the copy, so the value can still be wrong — only now it announces
  itself. Rejected as fixing the symptom.
- **Derive the revision as the repository's current commit.** Every commit would then make every
  member drift and reinstall, which is precisely what comparing content rather than commits
  exists to prevent.
- **Keep a general git source alongside the resolved one**, so a third-party crate stays
  expressible. Rejected: it retains the shape that produced the stale revisions, in order to serve
  no declaration that exists.

## Consequences

- **Desired state is the crate's content at the tracked remote branch, not at the local commit.**
  An unpushed commit is not installable, so treating it as desired would produce drift no run
  could close. This makes "a member installs only what was committed and pushed" something the
  model enforces rather than something an author remembers.
- **A crate whose installed commit is absent from the local clone cannot be assessed.** Cargo
  records the commit it resolved; comparing content requires that commit locally. Where it is
  missing — installed elsewhere, or force-pushed away — the crate reports as unreadable rather
  than converged.
- **Membership is resolved, so it requires the repository.** On a machine that has not cloned it
  yet, the crates are blocked until it is, and readiness already expresses this.
- Adding a crate to the workspace declares it; removing one, or leaving it in the workspace
  building no binary, uninstalls every binary cargo installed for it from the repository, as ADR
  0041 records. Withdrawing the workspace itself from the configuration uninstalls nothing, per
  ADR 0005.
- **The derivation lives in `cargo-workspace`**: `Locked::fingerprint_of`, over a workspace read at
  a commit, answers a member's `Fingerprint`, and `Member::binaries()` answers what it installs. The
  judgement between the fingerprint a binary was built from and the one desired lives in
  `member-currency`. Apply reads both, and so does any other program that judges the same binaries.
- The fingerprint covers the crate's own subtree, the crate's closure in the lockfile, and the
  subtree of every crate it reaches by a path dependency — normal, build and target-specific,
  directly or through another, including one inherited from `[workspace.dependencies]` — along
  with the part of the workspace manifest binding the crate and each crate it so reaches,
  because a dependency change alters the built binary without touching the crate. A
  dev-dependency's subtree is left out: `cargo install` never builds one.
- **A crate's lock closure is every lockfile entry reached from its own through dependency
  edges**, each entry read as its name, version, source, checksum and resolved dependencies, so a
  transitive dependency counts by construction and a lockfile change reaching only other crates
  leaves this one converged. The closure starts from the normal and build dependencies the manifests
  declare, so what only tests use never marks a binary stale. The lockfile records edges for every
  platform without telling them apart, so the closure takes them all: over-reaching rebuilds a crate
  a narrower reading would have spared, and never misses one it needed. Over the
  85 lockfile-changing commits of the workspace measured, from 2026-08-29 to 2026-09-29, hashing
  the whole lockfile would have rebuilt 2,263 crates and the closure rebuilds 268. That closure
  still took the dev-dependencies, so it is an upper bound on what this one rebuilds.
- **A package taken from a git source is compared by its content, not by its pinned commit**: its
  subtree and what it inherits, and those of every crate it reaches by path in its own repository at
  that commit. Moving a pin then rebuilds only the members whose shared crates changed. That
  repository's lockfile, profiles, `[patch]`, `[replace]` and resolver are left out, because cargo
  ignores all of them for a dependency. The repository is the one cargo fetched to build the package,
  under `git/db` in cargo's home. Where none there holds the commit, or its workspace is refused, the
  commit itself is compared, which may rebuild a member that did not need it and never misses one
  that did. A repository there that cannot be read is compared the same way and its fault is written
  to the run's log, because refusing the run over cargo's cache would cost more than the rebuild.
- **The workspace manifest is fingerprinted by the part that binds the crate**: what every member
  is bound by without opting in — the resolver cargo applies, profiles, `[patch]` and `[replace]`
  — and only what the crate opts into: each `[workspace.package]` field it marks
  `.workspace = true`, each `[workspace.dependencies]` entry it inherits in a normal or build
  dependency table, platform-specific ones included, and `[workspace.lints]` where it sets `lints.workspace = true`. The resolver is
  `workspace.resolver`, else the root package's `resolver`, else the one its edition implies,
  written as that one resolved value whichever spelling yields it. Membership, and whatever only
  another crate inherits, say nothing about how this one is built. The part is read as TOML and
  written back with its keys sorted, so the order a manifest is written in never moves the
  fingerprint. None of that workspace's 21 root-manifest commits in the same month changed more
  than membership.
- **A workspace that cannot be read refuses the whole run.** Cloned but with no tracked remote
  branch, an unparseable manifest, a member stating an edition `cargo-workspace` does not support, a
  member inheriting what the manifest does not hold, a member whose hosts do not read, no lockfile,
  or a lockfile naming a dependency it holds no entry for or holding no entry for a member: each
  leaves which crates exist, or what they are built from, unknown, and a source that decides which resources exist
  cannot fail softly the way a source that describes one resource can. The refusal is
  `cargo-workspace`'s own, in its own words. A directory a member glob lists that holds no
  `Cargo.toml` is one of them, as it is for cargo. Reporting drift instead
  would apply a change set built from a membership nobody established, and a closure hashed
  around an entry it could not reach would read as a plausible fingerprint rather than as an
  error. ADR 0009 already refuses to apply any configuration it could not read; this is that rule
  reaching the resolved half of the configuration.
- **A workspace clone owned by another account is refused, and `safe.directory` is not read.**
  git-reading does not read it, and loosening that check for a workspace would loosen it for every
  reader. The refusal says that another user owns the clone.
- **Where `cargo-workspace` refuses the workspace at an older commit a binary is stamped with, every
  binary stamped with that commit is stale**, naming the commit and the refusal. A rebuild clears it
  only once the stamp moves, which any change to `Cargo.lock`, the root manifest or the member's
  build closure does. A second, more lenient reader for older commits is rejected, because it would
  be a second set of rules to keep in step with the first.
- **A workspace whose repository is not cloned contributes no members, and the change set names
  the workspace as uncloned.** Its members cannot be named, so the change set holds the workspace
  itself in a category of its own, its members unknown until the clone, and a change set or an
  apply's outcome holding one is not converged. Membership is not read over the network. The
  clone is itself a declared repository resource and appears in the change set as a change, so a
  first run on a bare machine still reads correctly and the crates arrive on the pass after the
  clone; a workspace still uncloned at apply's last pass is carried into its outcome. The cost is
  that planning alone, on a machine that has not cloned yet, names the workspace without counting
  the work its members will need.
- **Membership is the members of the run's host that build a binary**, the ones for which
  `Member::binaries()` answers any: the binaries cargo would build, declared or inferred. A library-only member cannot be
  installed at all, so admitting one would fail on every run forever rather than once; adding a
  shared library crate to a workspace is ordinary, and it costs nothing here.
