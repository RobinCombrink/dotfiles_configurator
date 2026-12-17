---
status: accepted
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

The other two questions get homes of their own. Which estate root a repository clones into is
[ADR 0025](0025-a-resources-location-is-derived-never-declared.md)'s, decided by
ownership and never by where the file applies. The resources the program adds for itself (its own
currency, the search-path entry, the machine manifest) take their origin from the run, not from
whichever configuration loaded first; the configurator's release is public, so its currency needs
no account. The search-path entry is a registry variable, so a run on a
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
- **Every repository a loaded set declares has an estate root**, or the set is refused when it
  loads. A repository clones into the root of the estate whose owners include its owner; one whose
  owner no estate holds clones into the estate its declaring configuration declares, and a
  configuration declaring none is refused naming the resource. A configuration read from a
  repository clones that repository into the root of the estate holding its owner, and is refused
  when no estate does: a configuration's own estate never places its source.
- **An estate root's name keeps the estate's spelling**, `personal` and `work`; on Windows the existing
  `Personal` and `Work` directories are the same paths, so no clone moves. On Linux they are new
  directories, and a clone under the old `Personal` or `Work` is not moved.
- **The program's own resources belong to the run**, which carries no account, files root or
  estate root. The configurator's release is read without an account unless a configuration also
  declares a binary released from the configurator's repository; that configuration's account then
  reads it, as any repository is read as the first configuration declaring a binary from it.
- **Until the manifest is written at version 2**, the version 1 manifest a run writes names the
  repositories root joined with `Personal` or `Work` as its repositories directory, so a version 1
  reader still recovers the root as that directory's parent; nothing clones there.
- **Until the manifest is written at version 2**, an apply records only the machine's class and
  the sources it read. A run naming neither `--machine` nor `--host` reads that version 1 manifest
  as a workstation's, so a cloud host names both flags on every run.
