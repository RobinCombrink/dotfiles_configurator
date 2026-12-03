use std::future::{Future, IntoFuture};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Wake, Waker};
use std::thread;
use std::time::Duration;

use chrono::{TimeZone, Utc};
use proptest::prelude::*;

use super::*;
use crate::Clock;

const A_SECOND: Duration = Duration::from_secs(1);

fn nine_o_clock() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 9, 9, 0, 0)
        .single()
        .expect("a valid moment")
}

fn a_fake_clock() -> (FakeClock, TimeControl) {
    FakeClock::at(nine_o_clock())
}

fn pending_at(start: Instant, seconds: u64, registration: u64) -> Pending<u64> {
    Pending {
        deadline: Deadline::after(
            start,
            A_SECOND * u32::try_from(seconds).expect("a small count"),
        ),
        registration,
        waiting: registration,
    }
}

struct Recorded {
    name: &'static str,
    woken: Arc<Mutex<Vec<&'static str>>>,
}

impl Wake for Recorded {
    fn wake(self: Arc<Self>) {
        self.woken
            .lock()
            .expect("an unpoisoned record")
            .push(self.name);
    }
}

type Fired = (Vec<Pending<u64>>, Vec<Pending<u64>>, Instant);

fn fired_at(deadlines: &[u64], until: u64) -> Fired {
    let (clock, _control) = a_fake_clock();
    let start = clock.instant();
    let pending = (0_u64..)
        .zip(deadlines)
        .map(|(registration, seconds)| pending_at(start, *seconds, registration))
        .collect();
    let until = start + A_SECOND * u32::try_from(until).expect("a small count");
    let (fired, still_pending) = fire_due(pending, until);
    (fired, still_pending, until)
}

proptest! {
    #[test]
    fn firing_neither_loses_nor_invents_a_waiter(
        deadlines in prop::collection::vec(0_u64..20, 0..30),
        until in 0_u64..20,
    ) {
        let (fired, still_pending, _) = fired_at(&deadlines, until);

        prop_assert_eq!(fired.len() + still_pending.len(), deadlines.len());
    }

    #[test]
    fn firing_takes_exactly_the_waiters_whose_deadline_has_passed(
        deadlines in prop::collection::vec(0_u64..20, 0..30),
        until in 0_u64..20,
    ) {
        let (fired, still_pending, until) = fired_at(&deadlines, until);

        prop_assert!(fired.iter().all(|waiting| waiting.deadline.passed(until)));
        prop_assert!(still_pending.iter().all(|waiting| !waiting.deadline.passed(until)));
    }

    #[test]
    fn fired_waiters_come_out_in_deadline_then_registration_order(
        deadlines in prop::collection::vec(0_u64..20, 0..30),
        until in 0_u64..20,
    ) {
        let (fired, _, _) = fired_at(&deadlines, until);

        let fired_in_order = fired.windows(2).all(|pair| {
            (pair[0].deadline, pair[0].registration) < (pair[1].deadline, pair[1].registration)
        });
        prop_assert!(fired_in_order);
    }
}

#[test]
fn a_fake_clock_reads_the_moment_it_was_started_at() {
    let (clock, _control) = a_fake_clock();

    assert_eq!(clock.now(), nine_o_clock());
}

#[test]
fn advancing_moves_the_wall_clock_and_the_monotonic_clock_together() {
    let (clock, control) = a_fake_clock();
    let started = clock.instant();

    control.advance(A_SECOND * 90);

    assert_eq!(clock.elapsed(started), A_SECOND * 90);
    assert_eq!(clock.now(), nine_o_clock() + TimeDelta::seconds(90));
}

#[test]
fn a_waiter_registers_when_it_is_asked_for_rather_than_when_it_is_first_awaited() {
    let (clock, control) = a_fake_clock();

    let _waiter = clock.sleep(A_SECOND);

    assert_eq!(control.waiting(), 1);
}

#[test]
fn dropping_a_waiter_cancels_it() {
    let (clock, control) = a_fake_clock();
    let waiter = clock.sleep(A_SECOND);

    drop(waiter);

    assert_eq!(control.waiting(), 0);
}

#[test]
fn a_waiter_for_a_deadline_already_passed_is_never_pending() {
    let (clock, control) = a_fake_clock();

    clock.sleep(Duration::ZERO).wait();

    assert_eq!(control.waiting(), 0);
}

#[test]
fn a_blocked_thread_wakes_once_time_reaches_its_deadline() {
    let (clock, control) = a_fake_clock();
    let sleeper = {
        let clock = clock.clone();
        thread::spawn(move || {
            clock.sleep_blocking(A_SECOND * 5);
            clock.now()
        })
    };

    control.wait_for_waiters(1);
    control.advance(A_SECOND * 5);

    assert_eq!(
        sleeper.join().expect("the sleeper to finish"),
        nine_o_clock() + TimeDelta::seconds(5)
    );
}

#[test]
fn time_short_of_a_deadline_leaves_its_waiter_pending() {
    let (clock, control) = a_fake_clock();
    let waiter = clock.sleep(A_SECOND * 5);

    control.advance(A_SECOND * 4);

    assert_eq!(control.waiting(), 1);
    drop(waiter);
}

#[test]
fn an_awaited_waiter_is_woken_when_time_reaches_its_deadline() {
    let (clock, control) = a_fake_clock();
    let woken = Arc::new(Mutex::new(Vec::new()));
    let waker = Waker::from(Arc::new(Recorded {
        name: "awaiting",
        woken: Arc::clone(&woken),
    }));
    let mut waiting = pin!(clock.sleep(A_SECOND).into_future());
    assert!(
        waiting
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    control.advance(A_SECOND);

    assert_eq!(*woken.lock().expect("an unpoisoned record"), ["awaiting"]);
    assert!(
        waiting
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_ready()
    );
}

#[test]
fn one_advance_wakes_its_waiters_in_deadline_order_then_registration_order() {
    let (clock, control) = a_fake_clock();
    let woken = Arc::new(Mutex::new(Vec::new()));
    let mut waiters: Vec<_> = [("third", 3), ("first", 1), ("second", 1)]
        .into_iter()
        .map(|(name, seconds)| {
            let waker = Waker::from(Arc::new(Recorded {
                name,
                woken: Arc::clone(&woken),
            }));
            let waiting = Box::pin(clock.sleep(A_SECOND * seconds).into_future());
            (waker, waiting)
        })
        .collect();
    for (waker, waiting) in &mut waiters {
        assert!(
            waiting
                .as_mut()
                .poll(&mut Context::from_waker(waker))
                .is_pending()
        );
    }

    control.advance(A_SECOND * 3);

    assert_eq!(
        *woken.lock().expect("an unpoisoned record"),
        ["first", "second", "third"]
    );
}

#[test]
fn a_thread_that_waits_again_after_waking_waits_from_the_moment_it_woke() {
    let (clock, control) = a_fake_clock();
    let chained = {
        let clock = clock.clone();
        thread::spawn(move || {
            clock.sleep_blocking(A_SECOND);
            clock.sleep_blocking(A_SECOND);
            clock.now()
        })
    };

    control.wait_for_waiters(1);
    control.advance(A_SECOND);
    control.wait_for_waiters(1);
    control.advance(A_SECOND);

    assert_eq!(
        chained.join().expect("the chain to finish"),
        nine_o_clock() + TimeDelta::seconds(2)
    );
}

#[test]
fn work_run_advancing_wakes_from_each_wait_one_step_later() {
    let (clock, control) = a_fake_clock();

    let woke_at = control.run_advancing(A_SECOND, || {
        clock.sleep_blocking(A_SECOND);
        clock.sleep_blocking(A_SECOND);
        clock.sleep_blocking(A_SECOND);
        clock.now()
    });

    assert_eq!(woke_at, nine_o_clock() + TimeDelta::seconds(3));
}

#[test]
fn work_run_advancing_that_never_waits_leaves_the_clock_where_it_was() {
    let (clock, control) = a_fake_clock();

    let finished_at = control.run_advancing(A_SECOND, || clock.now());

    assert_eq!(finished_at, nine_o_clock());
}

#[test]
fn work_run_advancing_waits_longer_than_a_step_by_as_many_steps_as_it_needs() {
    let (clock, control) = a_fake_clock();

    let woke_at = control.run_advancing(A_SECOND, || {
        clock.sleep_blocking(A_SECOND * 5);
        clock.now()
    });

    assert_eq!(woke_at, nine_o_clock() + TimeDelta::seconds(5));
}

#[test]
fn work_run_advancing_ends_though_a_waiter_it_left_is_still_pending() {
    let (clock, control) = a_fake_clock();

    let left_waiting = control.run_advancing(A_SECOND, || {
        clock.sleep(Duration::from_secs(365 * 24 * 3600))
    });

    assert_eq!(control.waiting(), 1);
    drop(left_waiting);
}
