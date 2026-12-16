---
status: accepted
---

# A configuration declares at most one estate, the one it applies; it never declares an account

A configuration declared the account it acted as, and every resource it declared inherited that
account. The account agreed with the owner of what a resource reached only because every owner a
configuration built was forced into the configuration's estate. With the estate's account declared
in its `estate.json` ([ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)),
an account named by a configuration is a second copy of a fact the estate already holds, and the
owner, not the configuration, decides which account reaches it.

A configuration declares at most one estate, the one it applies, by the estate's name and the
folder of its dotfiles repository holding the estate's `estate.json`, and declares no account; a
machine carrying two estates applies a configuration for each. This program reads that
file as a foreign source, decoding only the keys of its `owners` object and its `account`, through
the `estates` crate's tolerant decoder, and refuses the apply, naming the file, where it is absent
or unreadable, holds no `owners` object, keys something GitHub would not name, or names no
`account`. It is read when the configurations are loaded, before anything is read from the machine,
and from the same revision as the configuration: a local source reads it from its checkout, and a
GitHub source through the contents API from the source's repository, with the folder taken from that
repository's root. The owners of the workspaces a configuration builds are keys of its estate's
`owners`, or the apply is refused, naming the configuration, the owner and the file. The owner of a
repository a configuration only clones is implied by nothing, since a clone of another's repository
is not work of the machine's.

Each estate is declared by exactly one configuration, and an owner belongs to exactly one estate.
Either collision is refused when the configurations are loaded, because a precedence rule between
two documents would make the answer depend on which one happened to win. An estate's name is also
the name of its estate root, so it is letters, digits, `-` and `_` alone, and never a name Windows
reserves for a device. Its folder is linked at `.dotconfig/estates/<name>`, resolved against the
configuration source's files root and converged as a symlink is.

## Considered options

- **An account per configuration, checked against the owner of its source.** Rejected: it agrees
  with the owners a configuration reaches only while every one of them is forced into its estate,
  and the account is already the estate's.
- **An account named on each resource.** Rejected: it restates on every resource what its estate
  already says, and puts a credential into the schema of every resource kind.
- **Adding the workspaces' owners to the estate's `owners`** rather than refusing a configuration
  whose file lacks one. Rejected: the machine would then place an owner in an estate whose own file
  does not name it.
- **Reading a GitHub source's `estate.json` from its local clone.** Rejected: a first apply has no
  clone to read, and a clone's file can lag the configuration read beside it without bound.

## Consequences

- **Credentials for more than one account are expected on one machine**, one per estate it carries,
  and each resource reaches GitHub as the account its owner's estate answers with.
- **An account is not part of a resource's identity.** Two clones sharing a name are told apart by
  the directory each claims, never by the account reaching them.
- **A configuration whose `estate.json` cannot be read does not load**, so a change to that file can
  break a load only by moving or retyping its `owners` object or its `account`.
