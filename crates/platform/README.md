# platform

`Platform` names the platform a binary runs on — `Windows` or `Elsewhere` — as a value. A function
whose behaviour differs by platform takes one as a parameter instead of branching on
`cfg!(windows)`, so both of its behaviours are tested on every host, Linux CI included.

`Platform::this_machine()` holds the crate's one `cfg!(windows)`. A binary's `main` is its only
caller, and everything below an entry point receives the platform as a value it was handed, never
by reading the machine itself. The workspace's `clippy.toml` bans the call through
`disallowed-methods`, and each `main` that reads it carries the one exemption, with its reason.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
