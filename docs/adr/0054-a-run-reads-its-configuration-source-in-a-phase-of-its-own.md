---
status: accepted
---

# A run reads its configuration source in a phase of its own, then reaches GitHub only through its estates

The estates a run reaches GitHub through are built from the configurations it reads and their
`estate.json` files ([ADR 0053](0053-a-configuration-declares-at-most-one-estate-and-never-an-account.md)),
so while it reads its configuration source it has no estates yet. Reading a GitHub source still
needs a credential when the source is private, and nothing in the source has been parsed at the
moment the credential is needed.

A run therefore has two phases, each a type. The source phase holds only a source reader, which is
one of three:

- **Local**, for a `local:` source, needing no credential.
- **Estated**, as the account of an estate installed under `~/.dotconfig/estates` whose owners
  include the source's owner, found by reading each installed `estate.json` through the `estates`
  crate's tolerant decoder. Where gh does not hold that account, or holds it expired, the account is
  signed in.
- **Signed in**, otherwise: an account gh already holds that can read the source's head commit, else
  one the person signs in with when asked to sign in with an account that can read the source's
  repository. An account that cannot read it is reported, left in gh, and the question is asked
  again.

The source phase's only credential is the `Reached<Read>` its source reader holds, for an account
gh holds or the person signs in with; what builds one is
[ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)'s.
The source reader is built only by parsing the source and by gh. The estated phase that follows
holds the run's own `Estates`, built from what the source phase read, and reaches GitHub only
through `Estates::credential_for`. Neither phase reads the machine manifest for a credential.

## Considered options

- **Reading the source as the account its owner names.** Rejected: a source owned by an
  organisation names no account, so it could not be read at all.
- **Reading the source through the estates the machine manifest records.** Rejected: the manifest
  is written by an earlier apply, so a fresh machine has none and an estate changed since is read as
  it was.

## Consequences

- **A source owned by an organisation is readable**, as an installed estate's account or as an
  account a person signs in with for it.
- **A fresh machine reads its first private source** as an account a person signs in with, since no
  estate is installed there yet.
- **No credential of the source phase reaches the estated phase**: a resource is reached as its
  owner's estate answers, never as the account that read the source.
