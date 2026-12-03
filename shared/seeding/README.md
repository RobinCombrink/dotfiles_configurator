# seeding

The one random source a test's seeders draw through, taken by path as a dev-dependency. A test
creates one `Seeding` with `seeding!()` and passes it as `&mut Seeding` to every seeder; the
seeders draw through rand's `Rng` methods and distributions on it, using the `rand` this crate
re-exports, so no consumer pins a rand version of its own.

The seed is `TEST_SEED` when it is set and a fresh draw otherwise. A `TEST_SEED` that is not a
`u64` fails the test naming what was written, rather than falling back to a fresh draw. Creating
a `Seeding` prints the line that reruns the test with the same draws, which libtest shows only
for a failing test:

```sh
TEST_SEED=8675309 cargo test -p tracker tests::alice_files_an_issue
```

The package comes from the calling crate's `CARGO_PKG_NAME`, and the test filter from the name
libtest gives the test's thread; a thread with no name, or one named `main`, leaves the filter
out.

`Seeding::accepted` is the only way a drawn candidate becomes a domain value. It takes a
constructor's `Result<T, E>`, with `E: Debug`, or its `Option<T>`; a refusal panics naming the
seed and, for an `Err`, the error's `Debug` form. Nothing redraws, so a constructor's refusal
is a failing test that reruns with the same draws rather than a value silently replaced.

A cucumber run takes one seed. The runner's `main` reads it once with `run_seed!()`, which
prints the line that reruns the whole target before the first scenario:

```sh
TEST_SEED=8675309 cargo test -p tracker --test filing_issues
```

Each World builds its own `Seeding` in a `before` hook with `RunSeed::for_scenario`, from the run
seed and the scenario's name through FNV-1a fixed in this crate rather than std's
`DefaultHasher`, so a printed run seed reproduces a scenario's draws after a toolchain bump.

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
