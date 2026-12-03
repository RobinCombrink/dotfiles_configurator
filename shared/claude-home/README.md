# claude-home

The machine-state root Claude Code keeps beneath the home directory — `~/.claude` — and every
named child it holds: the live set, the session registry, the project transcripts, the
watermark series, the skills and the dotfiles plugin installed among them, `settings.json`, the roster, the installed-plugin record, the
tool-decision log, the doctrine each session's readers were shown, and the issue-key cache. `ClaudeHome::on_this_machine()` derives the root; nothing else in the
workspace calls `home_dir()` for it, joins the directory name onto a home, or spells a child's
leaf name.

A machine with no home directory refuses through one type, `NoHome`, which converts into an
`io::Error` of kind `NotFound` for the consumers that report in `io::Result`. Before this crate
the same refusal was written five ways — `SeriesError::NoHomeDirectory`,
`candidate_queue::ReadError::NoHomeDirectory`, `EndpointError::NoHomeDirectory`,
`recording::NoHomeDirectory` and three bespoke `io::Error`s — each restating the same fact in
its own words.

`ClaudeHome::beneath` takes the home to derive from, so a test can point the whole layout at a
temporary directory without an environment variable.

`.claude` also appears inside a repository — `<repository>/.claude/skills`,
`<repository>/.claude/worktrees`. That is a different root holding a different set of things.
This crate speaks for one of them: `worktrees_within_a_checkout()` is where a checkout keeps its
agent worktrees, relative to it. `child_answer::main_checkout::MainCheckout::worktrees` joins it
onto the repository's main checkout, so the session daemon's slots, a workflow's lane trees and
the reaper's census name one directory from whichever checkout asks.

[GitHub issue #522](https://github.com/RobinCombrink/dotfiles/issues/522) records the review
that found the drift this crate closes: the root was derived by two different formulas, one
reading `home_dir()` and one reading `USERPROFILE` then `HOME`, so the same machine could
resolve two different roots depending on which binary asked.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
