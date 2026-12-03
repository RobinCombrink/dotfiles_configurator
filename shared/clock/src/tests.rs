use std::future;
use std::time::Duration;

use chrono::{TimeZone, Utc};

use super::*;

const A_MINUTE: Duration = Duration::from_secs(60);

fn a_fake_clock() -> (FakeClock, TimeControl) {
    FakeClock::at(
        Utc.with_ymd_and_hms(2026, 11, 9, 9, 0, 0)
            .single()
            .expect("a valid moment"),
    )
}

#[tokio::test]
async fn work_that_finishes_before_its_timeout_answers_its_result() {
    let (clock, _control) = a_fake_clock();

    let answered = timeout(&clock, A_MINUTE, future::ready(7)).await;

    assert_eq!(answered, Ok(7));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn work_still_running_when_its_timeout_passes_is_refused() {
    let (clock, control) = a_fake_clock();
    let racing = tokio::spawn(timeout(&clock, A_MINUTE, future::pending::<()>()));

    control.wait_for_waiters(1);
    control.advance(A_MINUTE);

    assert_eq!(racing.await.expect("the race to finish"), Err(TimedOut));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn work_short_of_its_timeout_is_still_awaited() {
    let (clock, control) = a_fake_clock();
    let racing = tokio::spawn(timeout(&clock, A_MINUTE, future::pending::<()>()));

    control.wait_for_waiters(1);
    control.advance(A_MINUTE - Duration::from_secs(1));

    assert!(!racing.is_finished());
    assert_eq!(control.waiting(), 1);
    racing.abort();
}
