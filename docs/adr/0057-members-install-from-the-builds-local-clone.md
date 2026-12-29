---
status: accepted
---

# Members install from the build's local clone

A workspace member was installed with `cargo install --git <url> --rev <commit>`, which fetched
the repository again into cargo's own git database, outside every clone and every directory an
estate root holds. The only channel that could tell that fetch which account to reach GitHub as was
the URL, so the URL carried the account: a credential chosen outside the estates
([ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)).
The fetch also repeated one the apply had just made
([ADR 0056](0056-clones-fetches-and-deepens-run-in-process-through-gix.md)).

Every member the apply's one build did not produce installs from the workspace's local clone:
`cargo install --locked --no-track --root <staging> --path <the build's worktree>/<member directory>`.
One it did produce is placed from that build, whose source is the same worktree, as
[ADR 0060](0060-a-workspace-builds-in-one-directory-and-its-built-members-are-placed.md) records.
The build's worktree is a detached worktree of the clone at the revision being built, one per
repository in the build cache, and it stays at that revision until every member built from it has had
its install attempted. A member's directory is read where the workspace lists its members. A member
install's source is a local path, and no install URL carries an account.

What is built is still a member's content at its clone's tracked remote branch
([ADR 0007](0007-workspace-membership-and-revision-are-resolved.md)), which the apply's fetch has
just brought in, so an unpushed commit in the clone is never installed.

## Considered options

- **`cargo install --git` from the remote, the account in its URL.** Rejected: the URL chose the
  credential where nothing else could see it, and the install fetched what the clone already held.

## Consequences

- **A member's install reaches GitHub for nothing of its own**; a git dependency of the workspace is
  fetched as that workspace's cargo configuration directs.
- **A build runs git in a linked worktree**, so a member's build script asking git for its stamp
  reads the worktree's checkout of the revision.
