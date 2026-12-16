---
status: proposed
---

# A configuration selects the machines it applies to by their labels

A machine carries labels, one per axis: its class, `personal` or `work`, says whose work it does;
its host, `workstation` or `cloud`, says what it can do. A configuration's `applies_to` is a
selector over those labels: each axis it names must equal the machine's, and an axis it leaves out
matches any value, so `{}` selects every machine and `{"class": "personal", "host": "workstation"}`
selects only a personal workstation. A run applies every configuration whose selector selects the
machine, and refuses only a machine no configuration selects. The machine manifest records the
labels. An invocation names the machine whole, `--machine` and `--host` together, or names
neither and replays both labels from the manifest as it replays the class today; naming one
without the other is refused, so no run pairs a host and a class nobody named together.

This supersedes [ADR 0014](0014-a-configuration-declares-which-machines-it-is-for.md)'s single
`Context` value. That value answered three questions with one closed set: which machines a file
applies to, which estate root its repositories clone into (`everywhere` cloned under `Personal`),
and, through the first `everywhere` file found, who owns the resources the program adds for itself.
A second axis given a slot of its own, a host file beside the class file, could not express a
resource wanted only on a personal workstation without a file for every combination of values,
which is the explosion yadm's per-combination alternates run into. The selector is Kubernetes'
`nodeSelector`: an AND of equalities over the machine's labels, with no precedence between the
configurations it selects.

A workstation has a human at it, credentials and services that outlive a run. A cloud host is an
ephemeral VM, such as a Claude Code cloud session: no human, no credential, a fresh disk every
session, and GitHub reachable only through a proxy for the repositories attached to the session.
The platform is not a label: it is read from the operating system, and becomes one only once a
single host spans two platforms.

The other two questions get homes of their own. A repository clones into the estate root of the
estate keying its owner, else of the estate its configuration declares, as
[ADR 0053](0053-a-configuration-declares-at-most-one-estate-and-never-an-account.md) relates a
configuration to its estates, the root's name written as the estate writes it; a repository whose
owner no estate keys, declared by a configuration declaring no estate, is refused when the set
loads. Ownership decides the estate root, never where the file applies. The resources the program adds
for itself (its own currency, the search-path entry, the machine manifest) take their origin from
the run, not from whichever configuration loaded first; the configurator's release is public, so
its currency needs no account. The search-path entry is a registry variable, so a run on a
platform without a registry carries none.

The configurator publishes a Linux x86_64 release, `dotfiles_configurator-linux-x86_64.tar.gz`,
beside the Windows zip, and its self-update reads the format the asset's extension names, amending
the zip-only reader of
[ADR 0016](0016-an-application-is-a-category-and-a-released-binary-is-one-shape.md).

## Considered options

- **A slot per axis: `everywhere`, exactly one class file and exactly one host file.** Rejected:
  an intersection needs a file per combination, and the slot refusals the docs describe were never
  counted by the code.
- **A third class, `cloud`.** Rejected: it conflates whose work a machine does with what it can do.
- **A selector on each resource.** Rejected: one fact, that a group of resources needs a personal
  workstation, would be restated on every resource that has it.
- **A list of contexts for `applies_to`.** Rejected by ADR 0014 for making `everywhere` a list of
  every value; the empty selector says it without one.

## Consequences

- **Every configuration's `applies_to` is rewritten** as a selector, and `everywhere`'s
  workstation-only resources move to a configuration selecting `{"host": "workstation"}`.
- **An unknown axis or value is refused when the file is read**, so a misspelt label cannot select
  nothing silently.
- **One source may hold configurations for several estates**, since each repository's estate root
  follows its owner's estate; the refusal of a source spanning two estate roots goes.
- **Every repository a loaded set declares has an estate root**, its owner's estate's or its
  configuration's.
- **An estate root's name keeps the estate's spelling**, `personal` and `work`; on Windows the existing
  `Personal` and `Work` directories are the same paths, so no clone moves.
