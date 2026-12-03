---
status: proposed
---

# A machine applies a configuration for its host

A machine is described on two independent axes: its class, `personal` or `work`, says whose work
it does; its host, `workstation` or `cloud`, says what it can do. A run applies the `everywhere`
configuration, exactly one for the machine's class and exactly one for its host, and refuses a set
missing any of the three. The machine manifest records the host beside the class, and an
invocation names it with `--host` as it names the class with `--machine`.

A workstation has a human at it, credentials and services that outlive a run. A cloud host is an
ephemeral VM, such as a Claude Code cloud session: no human, no credential, a fresh disk every
session, and GitHub reachable only through a proxy for the repositories attached to the session.
What differs between them is not the platform but what a resource may assume, so a configuration
for a host holds every resource that assumes it: winget packages, registry variables, `cmd`
commands and credential routing belong to `workstation`, and `everywhere` keeps only what every
host can apply.

The platform is not declared. It is read from the operating system the run is on, so no setting
can disagree with the machine it describes. A resource field for the platform waits until one
host spans two platforms; until then it would be a setting no machine varies.

The configurator publishes a Linux x86_64 release beside the Windows one, since a cloud host
downloads it before anything else is installed.

## Considered options

- **A third class, `cloud`.** Rejected: it conflates whose work a machine does with what it can
  do, and a work cloud host would need a fourth.
- **A platform selector on each resource.** Rejected: one fact, that a resource needs a
  workstation, would be restated on every resource that has it.
- **A configuration outside the class model, applied alone by a cloud host.** Rejected: it
  restates every link and package `everywhere` already declares.

## Consequences

- **The existing `everywhere` configurations are split**: their workstation-only resources move to
  a `workstation` configuration before a cloud host applies anything.
- **A cloud host's estate still names its account**; how the account is reached, through a login
  or through the session's proxy, is decided by the host, not by the estate.
