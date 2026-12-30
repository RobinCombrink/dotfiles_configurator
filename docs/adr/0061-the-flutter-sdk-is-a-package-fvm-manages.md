---
status: accepted
---

# The Flutter SDK is a package fvm manages, and a repository names no branch

Supersedes [ADR 0059](0059-a-clone-follows-the-branch-its-repository-declares.md).

A configuration declares the Flutter SDK as a package fvm manages. Declaring no version, it is kept
at the newest stable release fvm lists; declaring one, it is kept at exactly that release. It is
converged when fvm's `default` link leads to the wanted version's folder and fvm lists that version
as set up. That link is the only home of the version in use, and this program stores no copy of it.

Apply runs `fvm install <version> --setup` and, once that has succeeded, `fvm global <version>`. A
failed install therefore leaves the version in use as it was, and every other installed version
stays. The version is always a numbered release.

A repository resource names no branch. This program clones a declared repository and deepens the
clone as [ADR 0038](0038-a-clone-holds-its-whole-history-unless-it-declares-a-depth.md) says, and
whatever the clone has checked out is the person's.

Under ADR 0059 one folder, the clone of `flutter/flutter`, was both the SDK every project ran and a
person's working clone. Work in it held the SDK back, and following the branch moved the person's
work. Giving the SDK a folder of its own leaves nothing that needs a branch followed.

## Considered options

- **A clone following a branch.** ADR 0059's shape. Rejected because the two uses of its one folder
  want opposite things of it, and because it cost a set of holds deciding when a person's work was
  safe to move.
- **fvm's own `stable` folder.** One folder, so the link never moves. Rejected because fvm changes
  that folder in place: an upgrade that fails partway breaks the SDK in use, with no earlier
  version beside it.
- **The SDK's own `flutter upgrade`.** Needs no other program. Rejected because it too changes the
  SDK in use in place, and it offers no way to name one release.

Measured 2026-12-30 with fvm 4.4.1 on Windows 11, with no standard input and an empty cache:

| Command | Answer | Cost |
| --- | --- | --- |
| `fvm api releases --compress --limit 1 --filter-channel stable` | the newest stable release | 1.3 s |
| `fvm install 3.50.4 --setup` | installed and set up, asking nothing | 2 min 24 s |
| the same install again | exit 0 | 12 s |
| `fvm global 3.50.4` | exit 0, moving the link without elevation where Developer Mode is on | — |

## Consequences

- **The generation moves**, per [ADR 0028](0028-a-new-resource-kind-moves-the-generation.md). A
  document from the generation below is read with its `branch` dropped.
- **A plan reaches the network once for a Flutter SDK declaring no version**, and not at all for one
  that is pinned. A release list fvm cannot reach leaves the package unassessable with fvm's reason.
- **A link Windows refuses fvm is a failure carrying fvm's output.** It does not join the elevated
  batch, whose links are the ones this program makes itself
  ([ADR 0042](0042-what-the-machine-refuses-without-elevation-runs-in-one-elevated-batch.md)).
- **Installed versions accumulate**, since convergence is additive
  ([ADR 0005](0005-convergence-is-additive.md)) and a project may be pinned to any of them.
- **A clone behind its remote is converged**, whichever branch it is on.
