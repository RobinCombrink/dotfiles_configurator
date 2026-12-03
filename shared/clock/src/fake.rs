use std::future::Future;
use std::mem;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};

use crate::{Clock, Deadline, SystemClock, Wait};

#[derive(Clone)]
pub struct FakeClock {
    shared: Arc<Shared>,
}

pub struct TimeControl {
    shared: Arc<Shared>,
}

struct Shared {
    timeline: Mutex<Timeline>,
    registered: Condvar,
}

struct Timeline {
    origin: Instant,
    start: DateTime<Utc>,
    elapsed: Duration,
    pending: Vec<Pending<Arc<Slot>>>,
    registrations: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pending<T> {
    pub(crate) deadline: Deadline,
    pub(crate) registration: u64,
    pub(crate) waiting: T,
}

pub(crate) fn fire_due<T>(
    pending: Vec<Pending<T>>,
    until: Instant,
) -> (Vec<Pending<T>>, Vec<Pending<T>>) {
    let (mut fired, still_pending): (Vec<_>, Vec<_>) = pending
        .into_iter()
        .partition(|waiting| waiting.deadline.passed(until));
    fired.sort_by_key(|waiting| (waiting.deadline, waiting.registration));
    (fired, still_pending)
}

impl Timeline {
    fn instant(&self) -> Instant {
        self.origin + self.elapsed
    }

    fn now(&self) -> DateTime<Utc> {
        let elapsed = TimeDelta::from_std(self.elapsed)
            .expect("a fake clock advanced past what a wall-clock moment can represent");
        self.start + elapsed
    }

    fn next_due(&self, until: Instant) -> Option<Deadline> {
        self.pending
            .iter()
            .map(|waiting| waiting.deadline)
            .filter(|deadline| deadline.passed(until))
            .min()
    }
}

impl Shared {
    fn timeline(&self) -> MutexGuard<'_, Timeline> {
        self.timeline.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cancel(&self, registration: u64) {
        self.timeline()
            .pending
            .retain(|waiting| waiting.registration != registration);
    }
}

impl FakeClock {
    pub fn at(start: DateTime<Utc>) -> (FakeClock, TimeControl) {
        let shared = Arc::new(Shared {
            timeline: Mutex::new(Timeline {
                origin: SystemClock.instant(),
                start,
                elapsed: Duration::ZERO,
                pending: Vec::new(),
                registrations: 0,
            }),
            registered: Condvar::new(),
        });
        (
            FakeClock {
                shared: Arc::clone(&shared),
            },
            TimeControl { shared },
        )
    }
}

impl Clock for FakeClock {
    type Waiter = FakeWaiter;

    fn now(&self) -> DateTime<Utc> {
        self.shared.timeline().now()
    }

    fn instant(&self) -> Instant {
        self.shared.timeline().instant()
    }

    fn wake_at(&self, at: Deadline) -> FakeWaiter {
        let slot = Arc::new(Slot::default());
        let mut timeline = self.shared.timeline();
        let registration = timeline.registrations;
        timeline.registrations += 1;
        if at.passed(timeline.instant()) {
            slot.fire();
        } else {
            timeline.pending.push(Pending {
                deadline: at,
                registration,
                waiting: Arc::clone(&slot),
            });
            self.shared.registered.notify_all();
        }
        FakeWaiter {
            slot,
            shared: Arc::clone(&self.shared),
            registration,
        }
    }
}

impl TimeControl {
    pub fn advance(&self, by: Duration) {
        let until = self.shared.timeline().instant() + by;
        loop {
            let fired = {
                let mut timeline = self.shared.timeline();
                let Some(next) = timeline.next_due(until) else {
                    timeline.elapsed = until - timeline.origin;
                    return;
                };
                timeline.elapsed = next.instant() - timeline.origin;
                let (fired, still_pending) =
                    fire_due(mem::take(&mut timeline.pending), next.instant());
                timeline.pending = still_pending;
                fired
            };
            for waiting in fired {
                waiting.waiting.fire();
            }
        }
    }

    pub fn waiting(&self) -> usize {
        self.shared.timeline().pending.len()
    }

    pub fn wait_for_waiters(&self, count: usize) {
        let mut timeline = self.shared.timeline();
        while timeline.pending.len() < count {
            timeline = self
                .shared
                .registered
                .wait(timeline)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn run_advancing<T>(&self, step: Duration, work: impl FnOnce() -> T) -> T {
        let finished = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while self.waited_on_before(&finished) {
                    self.advance(step);
                }
            });
            let _finishing = Finishing {
                shared: &self.shared,
                finished: &finished,
            };
            work()
        })
    }

    fn waited_on_before(&self, finished: &AtomicBool) -> bool {
        let mut timeline = self.shared.timeline();
        loop {
            if finished.load(Ordering::Acquire) {
                return false;
            }
            if !timeline.pending.is_empty() {
                return true;
            }
            timeline = self
                .shared
                .registered
                .wait(timeline)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

struct Finishing<'run> {
    shared: &'run Shared,
    finished: &'run AtomicBool,
}

impl Drop for Finishing<'_> {
    fn drop(&mut self) {
        let _timeline = self.shared.timeline();
        self.finished.store(true, Ordering::Release);
        self.shared.registered.notify_all();
    }
}

#[derive(Default)]
struct Slot {
    state: Mutex<SlotState>,
    fired_signal: Condvar,
}

#[derive(Default)]
struct SlotState {
    fired: bool,
    waker: Option<Waker>,
}

impl Slot {
    fn state(&self) -> MutexGuard<'_, SlotState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fire(&self) {
        let waker = {
            let mut state = self.state();
            state.fired = true;
            state.waker.take()
        };
        self.fired_signal.notify_all();
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn fired(&self) -> bool {
        self.state().fired
    }
}

#[must_use = "a waiter waits only once it is waited on or awaited, and dropping it cancels"]
pub struct FakeWaiter {
    slot: Arc<Slot>,
    shared: Arc<Shared>,
    registration: u64,
}

impl Wait for FakeWaiter {
    fn wait(self) {
        let mut state = self.slot.state();
        while !state.fired {
            state = self
                .slot
                .fired_signal
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Future for FakeWaiter {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        let mut state = self.slot.state();
        if state.fired {
            return Poll::Ready(());
        }
        state.waker = Some(context.waker().clone());
        Poll::Pending
    }
}

impl Drop for FakeWaiter {
    fn drop(&mut self) {
        if self.slot.fired() {
            return;
        }
        self.shared.cancel(self.registration);
    }
}

#[cfg(test)]
mod tests;
