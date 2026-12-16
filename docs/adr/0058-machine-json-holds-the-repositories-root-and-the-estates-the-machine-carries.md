---
status: accepted
---

# machine.json holds the repositories root and the estates the machine carries, at generation 2

Programs this one does not own read `~/.dotconfig/machine.json` for where the machine keeps its
repositories and which estates it carries. At generation 1 it named one repositories directory, the
class's leaf beneath the root, and repeated each estate's owners and account. A machine with two
estates has two such directories, so the leaf answered only for one of them, and the owners and
accounts were second copies of what each estate's `estate.json` holds
([ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)).

At generation 2 the manifest records the repositories root, `C:/Repositories` on Windows and
`<home>/Repositories` on Linux, and `estates`, the list of the names of the estates the machine
carries, beside its version, its labels, its configuration sources and its slots per bank. An
estate's owners and account are read from its `estate.json`, linked at
`.dotconfig/estates/<name>`, and its estate root is derived as the repositories root joined with
its name, so neither is stored here. A repository clones into the estate root of the estate keying
its owner, else of the estate its configuration declares.

This program writes the manifest as a resource no configuration declares, so no document can name
it, and only an apply writes it. A reader reads generation 1 through a frozen generation 1 shape,
forward to generation 2: the host `workstation`, the repositories root the parent of the
repositories directory, and two slots per bank where none was recorded. Every reader reads either
generation before any apply writes generation 2.

## Considered options

- **Keeping each estate's owners and account in the manifest.** Rejected: a second copy of
  `estate.json`, written only at the last apply and lagging every change to the file since.
- **Recording each estate's root.** Rejected: derivable from the root and the estate's name, so a
  stored copy could only disagree with the derivation.

## Consequences

- **A bare machine has a manifest after its first apply**, before anything else is authored.
- **A manifest that is absent or names the wrong root is drift**, reported by a plan and rewritten
  by an apply; convergence stays additive ([ADR 0005](0005-convergence-is-additive.md)).
- **The path and the field names are a contract with programs this one does not own**, which no
  compiler checks across the boundary.
- **No machine class chooses a directory.** The class stays a label, and where a repository clones
  follows its estate.
