---
status: accepted
---

# A test checks the committed schema and the build never writes it

The configuration schema stays committed, because it is published: the dotfiles repository's
editor settings read it from `main` and this repository's read it from the working tree. It is
derived from the types the tool reads configurations with: a test renders
`schema_for!(Configuration)` and fails when the committed file differs, and the same test writes the
file when `UPDATE_SCHEMA` is `1`. The build script writes no schema.

Nothing regenerates the schema as part of a build, and it still cannot go stale unnoticed: a stale
schema fails the ordinary test run, locally and in CI.

## Considered options

- **Have the build script write the schema into the source tree.** Every build mutates a tracked
  file, and nothing compares the committed copy with the types: where a commit changes the types
  without staging the regenerated file, CI rebuilds, rewrites the tracked file, and passes.
- **Generate into `OUT_DIR` and fail the build on a difference.** It breaks every build,
  rust-analyzer's included, midway through a type change.
- **Keep the in-place write and check cleanliness afterwards.** It keeps a build that mutates
  tracked files.
- **`expect-test`.** The same comparison with its own update switch, but its last commit and
  release were 2024-12-21.
- **`insta`.** It writes each snapshot as a `.snap` file named after the test, under its own
  snapshot directory and behind a YAML metadata header, so its file cannot be the plain JSON
  schema published at `schema/configuration_schema.json`.

## Consequences

- **Regenerating the schema is a deliberate act.** A type change fails the schema test until the
  file is regenerated and committed with it.
- **The build script's only output is the Windows icon**, so a build leaves the working tree as it
  found it.
