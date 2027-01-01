# Performance

A journal of what was measured. The summary is kept current; an entry below it is never rewritten.

| Workload | Now | Before | Practical minimum |
| --- | --- | --- | --- |
| Build every test from nothing, Windows | 66 s | 325 s and 426 s | not measured |
| Rebuild every test after an edit to `src/lib.rs`, Windows | 8 s | 14 s | not measured |
| Read the workspace at older commits, in a plan, Windows | 0.7 to 1.6 s | 2 to 94 s | not measured |
| Fetch a workspace clone's tracked branch, Windows | 0.7 to 3.2 s | not fetched | not measured |

## 2027-01-01: fetching a workspace clone

Machine: Dell Pro Max 16 Plus, Core Ultra 7 265HX, Windows 11.
Command: a throwaway program, a release build, calling `machine::local::git`'s `clone` and `fetch`
one after another on throwaway clones over HTTPS. RobinCombrink/dotfiles_configurator is public and
was read anonymously, its `main` at `8e7d048`, 948 commits long a few commits before.
RobinCombrink/dotfiles is private and was read with a token, its `main` at `8c10528c7`, 9848 commits
long and 36 MiB packed; its times include asking gh for the token. A clone behind held the history up
to a commit that far back and nothing newer. Several clones fetched at once were not timed.

| Work | dotfiles_configurator | dotfiles |
| --- | --- | --- |
| Fetch, nothing new | 1.07, 0.94, 0.95, 0.71, 0.95 s | 1.71 s |
| Fetch, about 50 commits behind | 1.52, 1.66, 1.56 s | 2.12, 2.28 s |
| Fetch, about 500 commits behind | 2.20, 1.82, 1.97 s | 3.19, 2.58 s |
| Clone, whole history | 2.23, 1.93, 1.90 s | 7.15 s |

## 2026-12-31: reading the workspace at older commits

Machine: Dell Pro Max 16 Plus, Core Ultra 7 265HX, Windows 11.
Command: `dotfiles_configurator plan`, a release build, against dotfiles. The time is read from the
run logs under `~/.dotfiles_configurator/logs`: the gap between the last member's answer to
`--version` and the next line logged, in which the plan reads the workspace once for each commit a
binary names other than the tracked one. The times are approximate, since each gap in the log is
counted under the last line logged before it.

| When | Reading through | Plans | Older commits | Reading them |
| --- | --- | --- | --- | --- |
| 2026-12-28 and 2026-12-29 | git2, `workspace-lock` | 9 | not recorded | three at 84 to 94 s, six at 2 to 14 s |
| 2026-12-31, 00:24 to 07:58 | git2, `workspace-lock` | 12 | 3 or 4 | 3.5 to 8.2 s |
| 2026-12-31, 10:29 | git2, `workspace-lock` | 1 | 3 | 3.9 s |
| 2026-12-31, 10:26 to 10:28 | git-reading, `cargo-workspace` | 3 | 3 | 0.7, 0.7, 1.6 s |

The three slowest plans of the first row took 223, 278 and 279 s in all. The last two rows ran back
to back on the same machine state, and both named the same 36 stale members in the same words. The
slow plans of 2026-12-28 and 2026-12-29 were not reproduced, so what this change does to them is not
measured.

## 2026-12-30: build settings

Machine: Dell Pro Max 16 Plus, Core Ultra 7 265HX, Windows 11, rustc 1.99.1.
Command: `cargo test --workspace --no-run --locked`, at `27e17b6`. "From nothing" starts with no
`target` folder. "After an edit" adds one public constant to `src/lib.rs`. Each setting had a
checkout of its own, and the checkouts took turns.

**Less debug information is kept.** `debug = "line-tables-only"` beat full debug information in every
run. With full debug information, one `rustc` process spent minutes on the `convergence` test alone.

| `[profile.dev] debug` | From nothing | After an edit | `target` |
| --- | --- | --- | --- |
| full, the default | 425.6 s, 324.8 s | 13.8, 14.0, 24.4, 13.7 s | 13 GB |
| `line-tables-only` | 68.3, 65.6, 66.2 s | 8.3, 8.6, 8.4, 8.3, 7.8, 8.1 s | 5.7 GB |

**The `rust-lld` linker and dropping the empty test programs are not kept.** Both were timed on top
of `line-tables-only`, and neither was faster in every run. The empty test programs are those of
`main.rs`, `platform`, `non-empty`, `git-seeding` and `repository-file`.

| On top of `line-tables-only` | From nothing | After an edit | Test programs |
| --- | --- | --- | --- |
| nothing | 65.6, 66.2 s | 8.4, 8.3, 7.8, 8.1 s | 37 |
| `rust-lld` | 66.1, 65.9 s | 7.9, 8.1, 7.8, 7.8 s | 37 |
| no empty test programs | 66.2, 66.1 s | 7.9, 7.8, 7.9, 8.0 s | 32 |

The first round of this comparison is left out of both tables, because another build overlapped it.

**One test program per crate is kept for `child-answer` and `persisted-file`.** Its gain is about
0.7 s on a rebuild, and none from nothing. The command was
`cargo test -p child-answer -p persisted-file --no-run --locked`, at `bce4470` and its parent, with
`line-tables-only`. The edits were to `shared/child-answer/src/lib.rs`.

| Test programs | From nothing | First edit | Second edit |
| --- | --- | --- | --- |
| 15, one per test file | 7.3, 7.3, 7.6 s | 2.2, 2.3, 2.7 s | 3.1, 3.2, 3.2 s |
| 8, one per crate where possible | 7.4, 7.2, 7.2 s | 1.9, 2.0, 1.5 s | 2.6, 2.5, 2.2 s |

CI was not timed.
