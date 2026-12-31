---
status: accepted
---

# A run reads its configuration source in a phase of its own, then reaches GitHub only through its estates

The estates a run reaches GitHub through are built from the configurations it reads and their
`estate.json` files ([ADR 0053](0053-a-configuration-declares-at-most-one-estate-and-never-an-account.md)),
so while it reads its configuration source it has no estates yet. Reading a GitHub source still
needs a credential when the source is private, and nothing in the source has been parsed at the
moment the credential is needed.

A run therefore has two phases. The source phase takes each source from named to pinned, and only a
pinned source can be loaded. A pinned source holds everything loading it needs:

- **A `local:` source** holds the checkout it lies in, and needs no credential.
- **A `github:` source** holds its head commit and the GitHub client that read it, so every file is
  read at that one commit as that one account.

The account that reads a `github:` source is found in one of two ways:

- **An estate's account**, where an estate installed under `~/.dotconfig/estates` has the source's
  owner among its owners, found by reading each installed `estate.json` through the `estates` crate's
  tolerant decoder. Where gh does not hold that account, or holds it expired, the source needs that
  account signed in.
- **Anyone who can read it**, otherwise: an account gh already holds that can read the source's head
  commit, else the source needs a sign-in as an account that can read its repository. An account that
  signs in and cannot read it is reported, left in gh, and the question is asked again.

The installed `estate.json` files and their accounts' sign-ins are read once for all of a run's
sources. Where an installed `estate.json` cannot be read, a `github:` source is refused, since which
account reads it is unknown, and a `local:` source is still pinned.

Assessing a source answers that it is readable, and so pinned, or which sign-in it needs. A plan
reports the sign-ins and makes none; an apply makes them. Every source is assessed before anyone is
asked to sign in, and every source that cannot be pinned is reported together.

The source phase's only credential is the `Reached<Read>` of an account gh holds or the person signs
in with; what builds one is
[ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)'s.
The estated phase that follows holds the run's own `Estates`, built from what the source phase read,
and reaches GitHub only through `Estates::credential_for`. Neither phase reads the machine manifest
for a credential.

## Considered options

- **Reading the source as the account its owner names.** Rejected: a source owned by an
  organisation names no account, so it could not be read at all.
- **Reading the source through the estates the machine manifest records.** Rejected: the manifest
  is written by an earlier apply, so a fresh machine has none and an estate changed since is read as
  it was.
- **Keeping the clients in a list beside the sources, looked up by repository.** Rejected: every
  lookup needs an answer for a source with no client, which cannot happen.
- **One source type with its stage as a type parameter.** As strict. Rejected: it lengthens every
  signature that takes a source, for two stages.

## Consequences

- **A source owned by an organisation is readable**, as an installed estate's account or as an
  account a person signs in with for it.
- **A fresh machine reads its first private source** as an account a person signs in with, since no
  estate is installed there yet.
- **No credential of the source phase reaches the estated phase**: a resource is reached as its
  owner's estate answers, never as the account that read the source.
