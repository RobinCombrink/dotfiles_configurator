---
status: accepted
---

# Clones, fetches and deepens run in-process through gix

This program cloned and deepened through git2, which took a token in-process for an account the
configuration chose, so its clones reached GitHub outside the estates every other program asks
([ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)).

Every clone, fetch and deepen runs in-process through gix. The caller asks
`Estates::credential_for::<Read>` with the repository's owner and the directory its clone goes
under, and hands the answer over; gix's credential closure answers from that and asks nobody. An
account reached answers with the account as the username and its token as the password, an
anonymous read answers with no credential, and a store or an erase does nothing. A token gh's
keyring cannot give fails the clone, fetch or deepen, naming the account, and nothing falls back to
another credential, git's configured helpers included. A clone that fails removes only what it
created; a folder that was there before is left as it was.

A new clone holds every branch and the standard fetch refspec, at whatever depth its repository
declares. Its files take the line endings `git clone` would give them on the machine:
`core.autocrlf` and `core.eol` are read from the system's and the user's git configuration for that
checkout alone, and are not written into the clone's own. Nothing else in those files is read, so
neither a credential helper nor a rewritten address set there reaches a clone.

A clone and a deepen wait for a connection only so long, and for an answer however long it takes,
since a large history can keep a server silent while it prepares one.

At the start of every apply, each existing workspace clone's tracked branch is fetched, moving its
remote-tracking ref as git's default refspec does and no other ref, and leaving the clone's depth
unchanged, so a member's currency is judged against the fetched tip. The clones are fetched
together, at most half the machine's logical processors at once and never fewer than two. They
share one deadline of 30 seconds for the whole phase, waiting for a turn included, and no fetch goes
on after it: gh is stopped where it has not handed a token over, gix's interrupt flag stops a fetch
between reads, and each web request is given only the time left as its own timeout. A fetch that
fails or is not finished by the deadline does not stop the apply or change its exit code: the clone
is judged against its last known tip and named as unfetched, with its reason, in the change set and
the closing summary. A plan fetches nothing, since a fetch writes refs and a plan cannot change the
machine
([ADR 0006](0006-plan-cannot-change-the-machine.md)).

A workspace of a checkout is not fetched, and is named neither fetched nor unfetched. It is judged at
the upstream commit the checkout holds, as the configuration beside it is read from what the checkout
holds.

A clone whose tracked branch belongs to a remote that does not name the declared repository over
HTTPS on github.com, such as a fork, another host or an SSH address, is neither fetched nor
deepened. The refusal names the address and comes before any token is read, so no account's token is
handed to an address no configuration declared.

A fetch follows no redirect, and a clone and a deepen follow one. gix sets a timeout on each web
request only through a hook that also makes it refuse every redirect, and a fetch without that
timeout could outlast the phase's deadline. A repository renamed on GitHub answers at its old name
with a redirect, so its clone stays unfetched, its reason saying that the repository has moved and
its declared name needs correcting, until the configuration declares the new name.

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
  clone. A member of a checkout's workspace follows what was last fetched into the checkout.
