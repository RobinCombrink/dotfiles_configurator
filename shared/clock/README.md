# clock

`Clock` is the wall clock and the monotonic clock as one value. A binary's `main` holds the
`SystemClock` and either reads the moment once and hands it down as a `DateTime<Utc>`, or hands the
clock itself to a long-running shell — a server, a supervisor loop, a watch loop — which reads
`now()` per request or event and waits through it. Domain functions take the moment, a `Deadline`
or an elapsed span as values and never a clock. Shells take `impl Clock`, never `dyn Clock`.

`SystemClock` holds the workspace's one call of `Utc::now`. The workspace's `clippy.toml` bans
`Utc::now`, `Local::now` and `SystemTime::now` through `disallowed-methods`, and `SystemClock`
carries the one exemption.

Waiting has one primitive, `wake_at`, which answers the clock's own `Waiter`: waited on by a
blocking thread through `Wait`, or awaited by a task. `sleep`, `sleep_blocking` and `timeout` are
built on it; `elapsed` reads `instant()`. A `Deadline` is built only by `Deadline::after`.

Awaiting the `SystemClock` and `timeout` sit behind the `async` feature, the only part that needs
tokio, so a crate that only reads and blocks takes no async runtime.

`FakeClock`, behind the `fake` feature and taken as a dev-dependency, starts at a moment a test
chooses. Only its `TimeControl` moves time, forward by `advance`, which steps to each pending
deadline in turn and wakes its waiters in deadline order, then registration order. Its waiter is a
future and a blocking wait at once, so one fake drives blocking threads and tokio tasks on one
timeline.

## Development

The crate is a member of the workspace rooted at the repository root, so the checks are the
repository's own declared sweep, run from there:

```sh
stop-gate run behaviour
```
