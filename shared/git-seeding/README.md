# git-seeding

Real git repositories for tests, built in temporary directories and taken by path as a
dev-dependency by any test that runs real git, unit-test modules under `src/` included. Every
repository is built by real git through `child-answer`'s `git_command()`, so a test can only hold
a repository git itself would make.

Each seeder takes `&mut Seeding` from the `seeding` crate, pins what the test names and draws the
rest — the committer, a commit's file, its contents and its message:

```rust
let mut seeding = seeding::seeding!();
let cloned = git_seeding::a_repository_cloned_from_a_bare_origin(&mut seeding);
let commit = git_seeding::a_commit(&mut seeding)
    .titled("feat: add the ledger")
    .made_in(cloned.path());
```

A repository starts on `DEFAULT_BRANCH`, `main`, rather than on whatever `init.defaultBranch` the
machine running the test configures, and commits unsigned whatever `commit.gpgsign` says.

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
