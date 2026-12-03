use std::time::Duration;

use clock::{Clock, SystemClock};

const A_SHORT_WAIT: Duration = Duration::from_millis(5);

#[test]
fn the_system_clock_sleeps_through_a_short_wait() {
    let clock = SystemClock;
    let started = clock.instant();

    clock.sleep_blocking(A_SHORT_WAIT);

    assert!(clock.elapsed(started) >= A_SHORT_WAIT);
}

#[tokio::test]
async fn the_system_clock_wakes_an_awaited_sleep() {
    let clock = SystemClock;
    let started = clock.instant();

    clock.sleep(A_SHORT_WAIT).await;

    assert!(clock.elapsed(started) >= A_SHORT_WAIT);
}

#[test]
fn the_system_clock_reads_a_moment_that_moves_forward() {
    let clock = SystemClock;
    let first = clock.now();

    clock.sleep_blocking(A_SHORT_WAIT);

    assert!(clock.now() > first);
}
