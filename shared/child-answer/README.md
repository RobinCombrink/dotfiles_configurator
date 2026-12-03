# child-answer

What a child process gave back, owned by one crate because every caller in the perimeter was
spelling it for itself — and five of them spelled "I could not ask" as a value a happy path
also produces, so an empty string, an empty vector or a `None` reached a decision as a
determined fact. **Child answer** is defined in the `GLOSSARY.md` beside this README and **Query
semantics** in `tools/ci-checks/GLOSSARY.md`; the decisions are
`docs/adr/0006-ci-check-state-reader.md` §4 and
`docs/adr/0013-refusing-to-work-from-incomplete-information.md` (all in the dotfiles repo
root).

`ask` takes a built `Command`, waits, and captures. It yields an `Answered` — the bytes the child
said, the bytes it complained on, and the status it exited with — or a `CouldNotAsk`, which carries
the whole invocation that was attempted and the reason it would not start.

`ask_feeding` asks any program the same way while writing an input to its stdin from a scoped
thread, so the input and the output move at once and neither pipe fills while the other waits. It
pipes all three streams itself and closes stdin once the input is written, so the child reads the
end of it. A broken pipe means the child stopped reading, and its exit status answers; any other
write failure, and a feeding thread that panics, is a `CouldNotAsk` rather than an answer missing
part of its question.

## Exiting non-zero is an answer

A child that ran and refused has told the parent something. `CouldNotAsk` is reserved for the spawn
failing, so the two can never arrive as one value, and a caller that wants to treat them alike says
so where it does it. The status travels rather than a boolean because a boolean is the loss this
crate exists to prevent; nothing in the perimeter branches on a specific code today.

Every `Answered` names the invocation that produced it: `ask`, `ask_feeding` and `git_in` record it,
and a caller running its own child builds one through `Answered::from_output`, handing over the
`Command` it ran. A caller that needs success says so with `required()`, which turns a non-zero exit
into a `Refused` carrying that invocation, the exit status and the complaint. A probe — `merge-base
--is-ancestor`, `cat-file -e` — reads the status instead, because its non-zero exit is the answer.

## The bytes are the answer and only stdout decodes strictly

`said()` decodes stdout strictly and hands back a `NotText` when it will not decode, so an answer
that is not text refuses instead of arriving as a plausible string.

`complaint()` is deliberately the other way round. Stderr is prose rendered for a human and is never
parsed into a domain value, so it is decoded lossily: a mangled byte costs one illegible character
rather than the entire diagnostic that explains a refusal.

## Git is asked with the redirecting variables cleared

`git_environment::git_command` builds the `Command` for a git child. Git exports every
`REDIRECTING_VARIABLES` entry to the hooks it runs and each one outranks `-C`, so a git child
spawned inside a hook would otherwise answer for the hook's own repository however it was pointed
elsewhere. `INJECTING_VARIABLES` holds the variables that inject configuration, and `git_command`
and `unredirected` clear them too, so a git child a tool spawns reads the configuration on disk
rather than configuration a caller's environment injected. Both lists live here, beside the seam
that spawns them, so the variables have one home rather than one per crate that asks git
something. `git_environment::credential_command` builds `git credential` with only the redirecting
variables cleared and keeps the console a credential helper may need, so it answers for the right
repository from inside a hook while a helper injected through configuration, or one that interacts,
still answers. `git_environment::git_in` asks git in a
directory through that `Command`, passing the directory as `-C`, so a directory that does not exist
is git's own refusal and arrives as an answer.

`common_directory::git_common_directory` asks git where a worktree's common git directory is,
the one every worktree of a repository shares, and is the only way to construct a
`CommonDirectory`: the locks and files a repository keeps for all its worktrees at once are
placed through it rather than through a `rev-parse` each caller spells for itself. Its refusal is
git's own — could not ask, refused, or not text — carried unchanged.

`main_checkout::MainCheckout::of` asks git, from any checkout of a repository, for the first entry
of `git worktree list --porcelain`, git's own main worktree, and holds it as `dunce::canonicalize`
spells it; `worktrees()` joins `claude-home`'s `.claude/worktrees` onto it, so every checkout of
one repository places its agent worktrees in one directory. The parent of the common git
directory is not used, because a submodule's and a `--separate-git-dir` repository's sit
elsewhere. A path git places in no repository refuses with that same `Unlocated`, and a bare first
entry refuses as `Bare`.

On Windows the child is also created without a console window. A caller detached from any console —
the session daemon's startup branch retirement is one — would otherwise give every git child a
console of its own, and with Windows Terminal as the default terminal each one opens a window. Every
caller captures what git says, so none of them loses anything by the window never existing.

## Launching a child nobody waits for

A child answer exists only where the parent waited and captured. Launching something nobody waits
for is a different act and carries no answer, and `spawn_detached` is the one launch for it,
decided in the dotfiles repository's ADR 0107, "A child nobody waits for is launched by
child-answer". On Windows it
clears the inherit flag on this process's three standard handles and nulls them across the spawn,
restoring both, so a descendant never holds the pipe a hook's harness reads to end of file; and it
creates the child with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`, so a Ctrl+C in the spawner's
console never reaches it. The caller's `Stdio`, environment and arguments are left as given.
Elsewhere it is `Command::spawn`.

## Every child starts here

No process starts outside this crate. `shared/clippy.toml` disallows `Command::new`,
`Command::spawn` and `Command::output` across the shared crates, test code included, so a child is
built by `git_environment::unredirected` or `git_environment::git_command`, each clearing
`REDIRECTING_VARIABLES` and `INJECTING_VARIABLES`, and started through one of the launches below.
`credential_command` is the one builder that keeps the injecting variables.

| Launch | The child it takes |
|---|---|
| `ask` | one waited for, its stdout and stderr captured into an `Answered` |
| `ask_feeding` | one waited for while an input is written to its stdin |
| `git_environment::git_in` | git, asked in a directory and waited for |
| `spawn_attached` | one its caller holds: polled at a deadline, streamed, relayed or killed |
| `spawn_detached` | one nobody waits for, outliving its spawner |

`spawn_attached` starts the command exactly as given — stdio, environment, arguments and creation
flags untouched — and returns std's `Child`; a failed start is a `CouldNotAsk` carrying the whole
invocation, as it is for `ask`. Choosing attached rather than detached is the caller's judgement,
made visible because every start names one.

`Command::status` and Unix `exec` are the only starts outside the crate: an interactive hand-over
whose exit code is the product, such as `claude-session`'s `hand_over` or `session-daemon`'s
`attach`, runs a command built by `unredirected` through `status`.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
