use std::time::{Duration, Instant};

const A_CENTURY: Duration = Duration::from_secs(100 * 365 * 24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Deadline(Instant);

impl Deadline {
    pub fn after(instant: Instant, duration: Duration) -> Self {
        Self(instant + duration.min(A_CENTURY))
    }

    pub fn passed(self, at: Instant) -> bool {
        at >= self.0
    }

    pub fn remaining(self, at: Instant) -> Option<Duration> {
        if self.passed(at) {
            return None;
        }
        Some(self.0 - at)
    }

    pub fn admits(self, at: Instant, wait: Duration) -> Option<Duration> {
        self.remaining(at).and_then(|left| left.checked_sub(wait))
    }

    #[cfg(any(feature = "async", feature = "fake"))]
    pub(crate) fn instant(self) -> Instant {
        self.0
    }
}

#[cfg(test)]
mod tests;
