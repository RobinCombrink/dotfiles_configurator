# git-names

The names git gives things, each validated where it is read, and the parsers that turn git's
text into them. Every crate in the workspace that reads or hands git a name takes it from here;
the code that runs git stays in `child-answer`.

- `Commit` — exactly forty lower-case hexadecimal characters, abbreviated to ten wherever a
  person reads it. A stored commit decodes only as a full one.
- `Revision` — the commit-ish a git command resolves: a commit, a branch, a ref, `HEAD`, or an
  ancestor of one. A function handing git something to resolve takes a `Revision`; one needing
  a fixed commit takes a `Commit`, and the only ways from the first to the second are
  `git_reading::Repository::resolve`, which reads the repository in process, and
  `child_answer::revision::resolved`, which asks `git rev-parse`.
- `BranchName`, `RefName`, `RemoteName` — refuse what `git check-ref-format` refuses without
  needing git to ask, and serialize as their bare text. A `RemoteName` is refused wherever
  `refs/remotes/<name>/HEAD` would be, and for a `/` besides. A remote's refs are spelled here
  alone: `RemoteName::branches_prefix` is its `refs/remotes/<name>/`, `RefName::remote_head`
  its `HEAD` beneath that, `BranchName::remote_reference` one of its branches, and
  `RefName::remote_branch` reads a branch back out.
- `PushedTo` — git's `<repository>` argument, the repository a push names, sorted as git sorts
  it: a `Location::Url` where the spelling holds `://`, or a `:` before any `/` that is not a
  drive letter's; otherwise a `RemoteName` where it is one, and a `Location::Path` where it is
  not. It refuses nothing, since git accepts all three.

`cherry::unlanded_commits` reads what `git cherry -v` printed into the commits whose change the
upstream lacks, each a full `Commit` with its subject, so the `+ ` marker has one home. A line
that is not a marked full commit and its subject refuses the whole answer rather than dropping
out of it, because a dropped `+ ` line would read as a commit that landed. An empty commit
message is printed as the object and a trailing space, so it reads as an empty subject.

`worktree_list::listed_in` reads what `git worktree list --porcelain` printed: the repository's
own checkout apart from its linked worktrees, each registration's state (locked, prunable), a
bare checkout, and a detached head naming no commit, while `named` keeps every checkout git
named even where its stanza could not be read. A worktree's `Head` is a branch, a detached
commit, or a ref outside `refs/heads/`, so a worktree on such a ref is never taken for a branch.

`status::changes_in` reads what `git status --porcelain=v2 -z` printed into one `Change` per
path, refusing the whole answer over a record it cannot read; the doc comment on `Change` holds
when a path carries its index blob in `unless_content_is`.

[GitHub issue #1003](https://github.com/RobinCombrink/dotfiles/issues/1003) records the
decision: before this crate, a commit was four types with three abbreviation widths, and a
branch name was four types, three of which accepted any string.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
