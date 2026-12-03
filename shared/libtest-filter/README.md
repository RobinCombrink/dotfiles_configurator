# libtest-filter

Whether a `harness = false` test binary was handed a libtest test filter. `cargo test -p
<package> <test>` hands `<test>` to every test binary of the package, so a cucumber-rs runner,
which takes no positional argument, refuses it and fails a run that only meant to pick one
libtest test. Each `harness = false` runner calls `libtest_filter::exit_when_named()` first in
its `main`, which runs nothing and exits 0 when the first argument is a filter, as libtest does
when none of its tests match one. Its own crate because every crate with such a runner needs it
as a dev-dependency, and `seeding` is not where a filter decision belongs.
