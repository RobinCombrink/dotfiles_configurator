---
status: accepted
---

# The links to a directory's marked folders are resolved from it

A `directory_links` resource names a source directory in the dotfiles repository, a link directory
and a marker. Every folder directly in the source directory that holds the marker is linked at
`<link directory>/<folder name>`. Which folders those are is read from the source directory when the
change set is produced, as a workspace's members are
([ADR 0007](0007-workspace-membership-and-revision-are-resolved.md)), so adding a folder to the
repository links it with no edit to a configuration.

A hand-kept list of one `symlink` per folder is a copy of the directory. Two branches that each add
a folder both append to that list and conflict, although the folders themselves do not.

Each folder becomes an ordinary symlink, read, converged, reported and claimed as a declared one is.
A link already in place from a `symlink` entry therefore needs no change when the entry gives way to
a directory-links resource, both may be declared together, and a `symlink` that links another source
at the same path is refused as a conflicting claim.

## What is removed

A link in the link directory that nothing declares is removed where its target lies under the source
directory and is a folder without the marker, whether that folder is gone or still on disk. A
folder git deleted often stays behind holding only ignored files, and a link to it would go on
offering what the repository no longer holds. A link pointing anywhere else, and a link to a file,
is left alone by this rule.

Convergence stays additive ([ADR 0005](0005-convergence-is-additive.md)): the link's own target
shows that it came from the source directory, which is the readable ownership that decision asks for,
and a resource declaring every marked folder is what makes its absence from the set a fact rather
than a guess. Withdrawing the resource itself ends the tool's interest in its links.

A marker that could not be read is not a marker that is absent, so a link whose target could not be
judged is kept and reported as undecided, as is a link directory that could not be listed. A link into the source directory is judged by this rule alone, and never by the one
that removes a dangling link beside a declared one, so nothing is removed while the source directory
cannot be read.

## A source directory that cannot be read

Where the repository holds no source directory, or the directory or one folder's marker cannot be
read, the resource is blocked and the rest of the run goes on. A missing directory is not an empty
one: read as empty, a mistyped path would remove every link. Where the dotfiles repository is not cloned yet it is blocked on the clone,
and its links follow in the same apply.

ADR 0007 refuses the whole run over a workspace it cannot read. There an unknown membership also
decides which installed binaries no member claims, and each member is built from source, so a run
that went on could act on a membership nobody established. Here the resource stands in the change set
in place of its links: nothing is linked and nothing removed on its behalf, and no other resource
depends on which folders it holds.

## Considered options

- **Resolving every family of symlinks.** The other links name files and folders scattered over the
  repository with a link path of their own each, so nothing derives one from the other.
- **One file per link**, so that two branches add two files. It ends the conflict and keeps the copy,
  which can still name a folder wrongly.
- **Linking every folder except those a list names.** A new folder that is not meant to be linked is
  linked until someone extends the list.
- **Writing the marker into this program.** What marks a folder is a fact about the directory being
  linked, and this program does not own that directory.
- **An optional marker.** Omitting it links every folder, which is the exclusion list's fault again.
  An empty marker, which every folder holds, is refused for the same reason.
- **Leaving the generation where it is.** [ADR 0028](0028-a-new-resource-kind-moves-the-generation.md)
  moves it for every new kind.
- **A source directory in another declared repository**, as
  [ADR 0048](0048-a-symlink-may-be-sourced-in-a-repository-its-configuration-declares.md) allows a
  symlink. No configuration needs one.

## Consequences

- **The resource claims no identity**, because two of them may share a link directory. Each link
  claims its own path, so two that hold a folder of one name are refused.
- **A conflict between a resolved link and a declared one is found when the change set is produced**,
  not when the configurations are read, since the folders are unknown until then.
- **It is part of generation 18**, so a configuration declaring one states generation 18.
