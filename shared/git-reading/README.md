# git-reading

Reads a git repository inside the asking process through
[gix](https://github.com/GitoxideLabs/gitoxide), without spawning git. It has no method that
writes. It is one of the two places in the workspace that open a repository through gix: the
other is the configurator's `machine::local::git`, which clones, fetches and deepens.

```rust
use git_names::Revision;
use git_reading::Repository;

let repository = Repository::open(directory)?;
if let Some(head) = repository.resolve(&Revision::Head)?
    && let Some(tree) = repository.tree(&head)?
{
    let manifest = tree.blob("Cargo.toml")?;
}
```

- `Repository::open` discovers upward from the directory it is handed, a linked worktree
  included. It reads only the repository's own configuration: no `GIT_` variable, and no
  system or user configuration, redirects it. A repository another user owns is refused, as
  git refuses it, and `safe.directory` is not read, so one that git was told to trust is
  refused too. `.git/info/grafts` is not honoured.
- `Repository::open_at` opens the repository whose worktree or git directory is the directory it
  is handed, and refuses it where none is there rather than answering from one enclosing it. It
  otherwise reads and refuses as `Repository::open` does.
- `git_directory` answers where the repository opened keeps what it holds, a bare one's own
  directory.
- `resolve` turns a `git_names::Revision` into the `Commit` it names, peeling tags.
- `reference` answers the object a ref points at, following symbolic refs and leaving a tag
  unpeeled. On Windows a ref named for a device, such as `aux`, is read from `packed-refs` alone,
  since opening its loose file would open the device.
- `remote_url` answers a remote's URL as the repository's configuration writes it, without the
  rewriting `url.<base>.insteadOf` asks of git.
- `merge_base` answers the best common ancestor of two commits. Of several it answers the one
  `git merge-base` prints where no commit-graph is written: the one committed last, and the one
  git's walk meets first where they tie. A commit-graph changes no answer here, though it can
  change git's own where commits share a second or are dated before their parents.
- `tracked_commit` answers the commit named by the tracking ref of the branch checked out, or why
  none is tracked: `HEAD` is not on a branch, the branch has no commit yet, it follows no remote
  branch, or its tracking ref is not there or names something other than a commit. Following a
  local branch counts as following no remote one. A tracking ref naming a missing object is
  unreadable.
- `presence` answers whether the repository holds a commit: present, absent, or the id of a blob,
  tree or tag. A tag is not peeled.
- `is_shallow` answers whether the history is cut short, as `git rev-parse
  --is-shallow-repository` does.
- `tree` answers a commit's `Tree`, which borrows its repository.
- `Tree::blob` reads the content at a path separated by `/`; a symbolic link's content is the
  path it points at.
- `Tree::entry` answers what one path holds, a directory included, with its object id.
- `Tree::entries` lists every path beneath the tree, directories included, as
  `git ls-tree -r -t` does, and is unreadable where one of them is not UTF-8.
- `Tree::raw_entries` lists the same paths as the bytes git stores, whatever their encoding.
- `Tree::diff` names every path that changed between two trees, as `git diff-tree -r` does:
  directories are left out and a rename is one path removed and one added.

## Absent and unreadable are two answers

A revision, ref, path or merge base that is not there answers `Ok(None)`, and so does a commit
the repository does not hold. `Unreadable` is kept for a store that could not be read: it has one
variant per reading, naming what was being read and holding a fault of that reading's own type,
whose `source` is the underlying error where one was raised. No type of gix's is needed to build
or match one. A repository keeping its references anywhere but in files, or its objects as
SHA-256, is refused.

Nothing is fetched. In a partial clone, one whose configuration names a promisor remote, an
object the store lacks is the reading's `NotFetched` fault; in any other repository it is its
`Store` fault.
The store does not say why an object is missing, so one lost from a partial clone reads as
not fetched too.

## A repository is opened for one question

Open a `Repository` for each question answered, and never hold one across a `git` process that
writes, since what it has read of the store may no longer be what is there. It moves between
threads but is not shared by them.

## Same answers as git

The `same-answers` feature holds a harness that asks a repository the same questions through
this crate and through `git` processes, and reports every difference. At each first-parent
commit of `HEAD` it compares the commit and its first parent as resolved, the recursive tree
listing, the difference from the first parent, the content of every blob that difference names,
and the merge base with the previous commit and between a merge's parents. It reads every ref
once, the tracked commit once, and whether the history is shallow once. It asks for the presence
of each of those commits, of every object a ref names or `HEAD` lists, and of an id no object
has. It writes nothing to the repository: the git it asks never fetches, so a partial clone is
reported to differ at each object it has not fetched. It is run by hand:

```sh
cargo run --release -p git-reading --features same-answers --example same-answers -- <repository>
```

It prints the commits read, then each kind of read with whether it agreed and how many reads
that was, then each difference. It exits 0 where both sides agreed, 1 where they differed, and
2 where nothing was compared because one side could not be asked.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
