mod deadline;
#[cfg(feature = "fake")]
mod fake;
mod waiter;

#[cfg(feature = "async")]
use std::future::{Future, IntoFuture};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

pub use deadline::Deadline;
#[cfg(feature = "fake")]
pub use fake::{FakeClock, FakeWaiter, TimeControl};
pub use waiter::{SystemWaiter, Wait};

pub trait Clock: Clone + Send + Sync + 'static {
    type Waiter: Wait;

    fn now(&self) -> DateTime<Utc>;

    fn instant(&self) -> Instant;

    fn wake_at(&self, at: Deadline) -> Self::Waiter;

    fn elapsed(&self, since: Instant) -> Duration {
        self.instant().saturating_duration_since(since)
    }

    fn sleep(&self, duration: Duration) -> Self::Waiter {
        self.wake_at(Deadline::after(self.instant(), duration))
    }

    fn sleep_blocking(&self, duration: Duration) {
        self.sleep(duration).wait();
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SystemClock;

impl Clock for SystemClock {
    type Waiter = SystemWaiter;

    #[expect(
        clippy::disallowed_methods,
        reason = "SystemClock is the one reader of the wall clock; every other site takes the \
                  moment from a Clock a binary's main holds, or as a value handed down"
    )]
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "SystemClock is the one reader of the monotonic clock; every other site takes \
                  an instant from the Clock it is handed"
    )]
    fn instant(&self) -> Instant {
        Instant::now()
    }

    fn wake_at(&self, at: Deadline) -> SystemWaiter {
        SystemWaiter::until(at)
    }
}

impl SystemClock {
    #[expect(
        clippy::disallowed_methods,
        reason = "SystemClock is the one site that blocks a thread on the real monotonic clock; \
                  every other wait goes through a Clock's Waiter"
    )]
    fn blocked_until(self, at: Deadline) {
        if let Some(remaining) = at.remaining(self.instant()) {
            std::thread::sleep(remaining);
        }
    }
}

#[cfg(feature = "async")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the deadline passed before the work finished")]
pub struct TimedOut;

#[cfg(feature = "async")]
pub fn timeout<C, F>(
    clock: &C,
    duration: Duration,
    work: F,
) -> impl Future<Output = Result<F::Output, TimedOut>> + use<C, F>
where
    C: Clock,
    C::Waiter: IntoFuture<Output = ()>,
    F: Future,
{
    let expiry = clock.sleep(duration).into_future();
    async move {
        tokio::select! {
            biased;
            finished = work => Ok(finished),
            () = expiry => Err(TimedOut),
        }
    }
}

#[cfg(test)]
mod tests;
