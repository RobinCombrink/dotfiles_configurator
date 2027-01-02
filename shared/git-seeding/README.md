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

A repository starts on `DEFAULT_BRANCH`, `main`. Every `git` the crate runs reads neither the
system's nor the user's configuration, so a seeded repository is the same on every machine: its
commits, merges and tags are made unsigned and a merge never insists on a fast-forward. A seeded
repository also sets `commit.gpgsign` to false for itself, so a `git` the code under test runs
commits there unsigned too.

A test that needs an environment of its own runs again in a process of its own:
`process_of_its_own::running` takes the test's full name and its scenario. In the first process it
answers with a `ProcessOfItsOwn`, whose home is a fresh temporary directory and whose environment
names no git repository and no git configuration but what `with` adds; `succeeds` starts it and
asks that the one test passed. In that second process it runs the scenario and answers `None`.

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
