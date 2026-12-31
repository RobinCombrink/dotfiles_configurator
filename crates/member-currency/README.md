# member-currency

Whether the binaries a workspace's members installed are the ones its tracked commit builds. A
binary prints `<name> <commit>`, the commit it was built from, and it is current while that commit
gives its member the same fingerprint as the tracked one, as
[ADR 0040](../../docs/adr/0040-a-workspace-members-currency-is-read-from-the-build-its-binaries-report.md)
decided.

- `Stamp::reported_by` reads what a binary printed. Running `--version` stays with the caller, which
  hands over the printed text or its own failure `F`.
- `currency_of` judges one binary from its stamp, the tracked commit, the desired fingerprint and the
  fingerprint at the stamped commit. It answers an `OwnCopy`: current, or drifted with the
  `CopyDrift` that says why, in the words a person is shown.
- `own_copies_of` judges every member of a workspace. The caller supplies the read of a commit, which
  is asked for each distinct stamped commit once and never for the tracked one. A read that fails is
  the caller's own failure `E`, held by each binary built from that commit.

The fingerprint itself is `cargo-workspace`'s, derived with `Locked::fingerprint_of`.

## A change to the derivation

dotfiles takes this crate and `cargo-workspace` through a pin on this repository. A change to the
derivation is followed by moving that pin. Until it moves, a report built in dotfiles judges by the
older derivation, so it may lag the installed `dotfiles_configurator` and name a binary apply holds
current, or the reverse. Apply's answer is the one that decides what is installed.

## Measured

Machine for both: Dell Pro Max 16 Plus, Core Ultra 7 265HX, Windows 11, on 2026-12-31, against
dotfiles at `323ab29a3`.

- **Deriving every member takes 0.30 to 0.36 s**: 137 members, over nine runs of a release build that
  opens the repository, loads the workspace and its lock, and calls `fingerprint_of` for each member.
  Reading the pinned repositories from cargo's `git/db` made no difference that stood out from the
  spread of the runs.
- **An edge from `hook-dispatcher` to this crate adds 1 package to its closure of 355**: this crate.
  Everything beneath it is already there through `stop-gate`. Counted as dotfiles ADR 0103 counts,
  with `cargo tree -e normal` for `x86_64-pc-windows-msvc`, comparing packages by name because the two
  repositories' locks hold different versions of the same packages.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
