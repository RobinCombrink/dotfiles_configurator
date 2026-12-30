---
status: accepted
---

# Clones, fetches and deepens run in-process through gix

This program cloned and deepened through git2, which took a token in-process for an account the
configuration chose, so its clones reached GitHub outside the estates every other program asks
([ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)).

Every clone, fetch and deepen runs in-process through gix, and gix's credential closure asks
`Estates::credential_for::<Read>` with the repository's owner and the clone's directory. An account
reached answers with the account as the username and its token as the password, an anonymous read
answers with no credential, and a store or an erase does nothing. A token gh's keyring cannot give
fails the clone, fetch or deepen, naming the account, and nothing falls back to another credential.
A clone that fails removes only what it created; a folder that was there before is left as it was.
A clone takes the repository, its URL and its directory, and no account.

At the start of every apply, each existing workspace clone's tracked branch is fetched, moving its
remote-tracking ref as git's default refspec does and leaving the clone's depth unchanged, so a
member's currency is judged against the fetched tip. The fetches share one deadline for the whole
phase. A fetch that fails or is not finished by the deadline does not stop the apply or change its
exit code: the clone is judged against its last known tip and named as unfetched, with its reason,
in the change set and the closing summary. A plan fetches nothing, since a fetch writes refs and a
plan cannot change the machine ([ADR 0006](0006-plan-cannot-change-the-machine.md)).

git-reading opens a repository to read it, whether a clone is shallow and every workspace read
included, and has no method that writes. So this program opens repositories in one module of its
own for the clone, the fetch and the deepen alone, the workspace's second place that opens a
repository, and clippy's `disallowed-methods` bans gix's opening everywhere else.

## Considered options

- **The git CLI, with this program as its own credential helper.** Rejected: a clone would need Git
  installed first, and progress would be parsed from Git's standard error.
- **Keeping git2.** Rejected: its credential callback takes an account chosen outside the estates.

## Consequences

- **A repository resource requires nothing installed.**
- **A later `git fetch` in a clone takes git's own route**, through git's credential helper, which
  asks the same estates.
- **A member's currency follows the remote on every apply**, not only after a person fetches its
  clone.
