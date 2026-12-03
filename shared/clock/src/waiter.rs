use crate::{Deadline, SystemClock};

pub trait Wait {
    fn wait(self);
}

#[must_use = "a waiter waits only once it is waited on or awaited"]
pub struct SystemWaiter(Deadline);

impl SystemWaiter {
    pub(crate) fn until(at: Deadline) -> Self {
        Self(at)
    }
}

impl Wait for SystemWaiter {
    fn wait(self) {
        SystemClock.blocked_until(self.0);
    }
}

#[cfg(feature = "async")]
impl std::future::IntoFuture for SystemWaiter {
    type Output = ();

    type IntoFuture = std::pin::Pin<Box<tokio::time::Sleep>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(tokio::time::sleep_until(tokio::time::Instant::from_std(
            self.0.instant(),
        )))
    }
}
