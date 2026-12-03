use std::time::{Duration, Instant};

use chrono::{TimeZone, Utc};
use proptest::prelude::*;

use super::*;
use crate::{Clock, FakeClock};

const A_SECOND: Duration = Duration::from_secs(1);

fn an_instant() -> Instant {
    let (clock, _control) = FakeClock::at(
        Utc.with_ymd_and_hms(2026, 11, 9, 9, 0, 0)
            .single()
            .expect("a valid moment"),
    );
    clock.instant()
}

const A_NANOSECOND: Duration = Duration::from_nanos(1);

fn remaining_by_its_rule(due: Duration, offset: Duration) -> Option<Duration> {
    due.checked_sub(offset).filter(|left| !left.is_zero())
}

proptest! {
    #[test]
    fn a_deadline_has_passed_exactly_from_the_moment_it_falls_due(
        due in 0_u64..10_000_000_000,
        offset in 0_u64..10_000_000_000,
    ) {
        let start = an_instant();
        let (due, offset) = (Duration::from_nanos(due), Duration::from_nanos(offset));

        let passed = Deadline::after(start, due).passed(start + offset);

        prop_assert_eq!(passed, offset >= due);
    }

    #[test]
    fn a_deadline_states_the_time_left_until_it_falls_due_and_none_after(
        due in 0_u64..10_000_000_000,
        offset in 0_u64..10_000_000_000,
    ) {
        let start = an_instant();
        let (due, offset) = (Duration::from_nanos(due), Duration::from_nanos(offset));

        let remaining = Deadline::after(start, due).remaining(start + offset);

        prop_assert_eq!(remaining, remaining_by_its_rule(due, offset));
    }

    #[test]
    fn a_deadline_admits_a_wait_ending_no_later_than_it_falls_due_and_states_the_slack(
        due in 0_u64..10_000_000_000,
        offset in 0_u64..10_000_000_000,
        wait in 0_u64..10_000_000_000,
    ) {
        let start = an_instant();
        let (due, offset, wait) = (
            Duration::from_nanos(due),
            Duration::from_nanos(offset),
            Duration::from_nanos(wait),
        );

        let admitted = Deadline::after(start, due).admits(start + offset, wait);

        prop_assert_eq!(admitted, admitted_by_its_rule(due, offset, wait));
    }
}

fn admitted_by_its_rule(due: Duration, offset: Duration, wait: Duration) -> Option<Duration> {
    match offset < due && offset + wait <= due {
        true => Some(due - offset - wait),
        false => None,
    }
}

#[test]
fn a_deadline_admits_a_wait_ending_exactly_as_it_falls_due_with_no_slack() {
    let start = an_instant();

    let admitted = Deadline::after(start, A_SECOND).admits(start, A_SECOND);

    assert_eq!(admitted, Some(Duration::ZERO));
}

#[test]
fn a_deadline_admits_a_wait_ending_a_nanosecond_before_it_falls_due() {
    let start = an_instant();

    let admitted = Deadline::after(start, A_SECOND).admits(start, A_SECOND - A_NANOSECOND);

    assert_eq!(admitted, Some(A_NANOSECOND));
}

#[test]
fn a_deadline_refuses_a_wait_ending_a_nanosecond_after_it_falls_due() {
    let start = an_instant();

    let admitted = Deadline::after(start, A_SECOND).admits(start, A_SECOND + A_NANOSECOND);

    assert_eq!(admitted, None);
}

#[test]
fn a_deadline_admits_no_wait_at_all_once_it_has_fallen_due() {
    let start = an_instant();

    let admitted = Deadline::after(start, A_SECOND).admits(start + A_SECOND, Duration::ZERO);

    assert_eq!(admitted, None);
}

#[test]
fn a_deadline_has_not_passed_a_nanosecond_before_it_falls_due() {
    let start = an_instant();

    let passed = Deadline::after(start, A_SECOND).passed(start + A_SECOND - A_NANOSECOND);

    assert!(!passed);
}

#[test]
fn a_deadline_has_passed_at_the_moment_it_falls_due() {
    let start = an_instant();

    let passed = Deadline::after(start, A_SECOND).passed(start + A_SECOND);

    assert!(passed);
}

#[test]
fn a_deadline_has_passed_a_nanosecond_after_it_falls_due() {
    let start = an_instant();

    let passed = Deadline::after(start, A_SECOND).passed(start + A_SECOND + A_NANOSECOND);

    assert!(passed);
}

#[test]
fn a_deadline_states_a_nanosecond_left_a_nanosecond_before_it_falls_due() {
    let start = an_instant();

    let remaining = Deadline::after(start, A_SECOND).remaining(start + A_SECOND - A_NANOSECOND);

    assert_eq!(remaining, Some(A_NANOSECOND));
}

#[test]
fn a_deadline_states_no_time_left_at_the_moment_it_falls_due() {
    let start = an_instant();

    let remaining = Deadline::after(start, A_SECOND).remaining(start + A_SECOND);

    assert_eq!(remaining, None);
}

#[test]
fn a_deadline_further_off_than_an_instant_can_hold_has_not_passed_a_decade_on() {
    let start = an_instant();

    let deadline = Deadline::after(start, Duration::MAX);

    assert!(!deadline.passed(start + A_SECOND * 10 * 365 * 24 * 60 * 60));
}

const A_CENTURY_IN_NANOSECONDS: u64 = A_CENTURY.as_secs() * 1_000_000_000;

proptest! {
    #[test]
    fn a_deadline_lies_as_far_off_as_asked_up_to_a_century_and_no_further(
        due in A_CENTURY_IN_NANOSECONDS - 1_000_000_000..A_CENTURY_IN_NANOSECONDS + 1_000_000_000,
    ) {
        let start = an_instant();
        let due = Duration::from_nanos(due);

        let remaining = Deadline::after(start, due).remaining(start);

        prop_assert_eq!(remaining, Some(due.min(A_CENTURY)));
    }
}

#[test]
fn a_deadline_a_nanosecond_short_of_a_century_lies_where_it_was_asked() {
    let start = an_instant();

    let remaining = Deadline::after(start, A_CENTURY - A_NANOSECOND).remaining(start);

    assert_eq!(remaining, Some(A_CENTURY - A_NANOSECOND));
}

#[test]
fn a_deadline_a_century_off_lies_a_century_off() {
    let start = an_instant();

    let remaining = Deadline::after(start, A_CENTURY).remaining(start);

    assert_eq!(remaining, Some(A_CENTURY));
}

#[test]
fn a_deadline_a_nanosecond_past_a_century_lies_a_century_off() {
    let start = an_instant();

    let remaining = Deadline::after(start, A_CENTURY + A_NANOSECOND).remaining(start);

    assert_eq!(remaining, Some(A_CENTURY));
}
