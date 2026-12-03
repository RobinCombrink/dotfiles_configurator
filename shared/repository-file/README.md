# repository-file

`repository_file!("<path>")` is the one way a test reaches a file of this repository that sits
outside its own crate — the workflow scripts, `estates/`, the plugin's hook registrations. It
resolves the path against the root of the repository holding the calling crate, two levels above
that crate's manifest, and nothing more. It is a macro so that `CARGO_MANIFEST_DIR` is read in
the calling crate: a crate taking `repository-file` by git dependency reaches its own repository,
not the checkout cargo fetched.

Its value is the spelling, not the resolution: `stop-gate` reads the literal argument of every
call off the source, so a change to a path no Cargo package owns tests only the crates that read
it rather than the whole workspace. A test in `stop-gate` refuses any other route from
`CARGO_MANIFEST_DIR` to a `..` path, so an outside read cannot go unseen.
[GitHub issue #918](https://github.com/RobinCombrink/dotfiles/issues/918) records the decision.

The argument is a `&'static str`, and `stop-gate` reads it when it is a string literal at the
call site or a string constant the same file spells exactly once; anything else — a computed path,
a constant from another file — makes the scoping fall back to the whole workspace.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
