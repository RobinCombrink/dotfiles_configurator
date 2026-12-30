---
status: accepted
---

# The configurator installs itself from its own release

The configurator's source is the latest release of its own repository. Its actual state is the
version installed, read from the binary, rather than whether a binary is present at all. No
configuration declares it, as
[ADR 0019](0019-the-configurator-updates-itself-from-an-origin-it-carries.md) decides.

Cargo cannot be the route. This tool installs Rust, so installing it with Cargo requires Rust to
already be there, and the documented first step on a new machine becomes the very thing the tool
exists to do. A release asset inverts nothing: the machine fetches one file, and that file then
provisions everything including the toolchain.

Presence cannot be the reading. A check for the binary on the search path passes forever once it
has passed once, so the tool would install on a fresh machine and never update again. A check for
a literal version string is the copied derived value ADR 0007 exists to remove, one release
behind from the moment it is written. The release already carries the version and the build
already stamps it, so the comparison is between two things the machine can be asked for.

## Considered options

- **Install from the repository with Cargo**, exactly as the workspace tools are installed. The
  uniformity is real and it is why this was considered first. Rejected for the bootstrap
  inversion above, and because it puts a full dependency-tree build on every machine and every
  upgrade where a release asset is one download.
- **Read it with a presence check only.** Cheapest, and it solves a fresh machine. Rejected
  because it solves only that: the tool that keeps everything else current would be the one thing
  that never updates.

## Consequences

- **Replacing the running binary requires renaming it aside first.** Measured on Windows,
  2026-08-01: copying over a running executable fails, renaming over it fails, and renaming the
  running executable aside succeeds. An installer that writes in place will fail every self
  upgrade.
- **An upgrade takes effect for the rest of the run that performs it.** That run is handed to the
  build it installed, as ADR 0035 records.
- Every machine bootstraps out of band. Every later version is automatic; the first arrival
  cannot be, because nothing is yet running to make it so.
