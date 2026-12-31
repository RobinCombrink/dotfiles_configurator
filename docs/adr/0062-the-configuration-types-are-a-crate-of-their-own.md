---
status: accepted
---

# The configuration types are a crate of their own

Supersedes [ADR 0031](0031-the-configuration-module-tree-compiles-under-two-crate-roots.md).

A configuration describes what a machine ought to be and never reads one. The types that say so
are the `configuration` crate, which the configurator depends on. A crate cannot name one that
depends on it, so the compiler refuses any configuration type that reaches for the machine, and
nothing has to be compiled twice to prove it.

`Version` lives in that crate too, because a released binary's declaration says which word of its
output is a version, and the crate it belongs to is the lowest one that names it.

The build script sets the Windows icon and does nothing else, and names the icon as the one file
that reruns it. A build script that names no file is rerun by a change to any file in its package.

## Considered options

- **Compile the module tree a second time in the build script**, as ADR 0031 did, to avoid a second
  crate. The workspace has since grown to twenty other crates, so one more costs a manifest, while
  the second copy cost thirteen build dependencies, an explicit `#[path]` on every configuration
  module, and a compile of the whole tree whenever the build script ran.
- **A crate of its own for `Version`.** Nothing takes `Version` without also taking the
  configuration types.

## Consequences

- **What the configurator uses of a configuration is public.** Folding a path for comparison and
  the tools a resource needs were visible only inside the one crate, and are now part of the
  `configuration` crate's interface.
- **A fact about a machine that a configuration type needs is passed to it.** The crate has no way
  to read one.
- **The crate's own tests run only under `--workspace`** or by naming the package.
