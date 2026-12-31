#![cfg_attr(test, allow(clippy::disallowed_macros))]

mod own_copy;
mod plan;
mod stamp;

pub use own_copy::{CopyDrift, OwnCopy, Staleness, currency_of};
pub use plan::{StampedMember, own_copies_of};
pub use stamp::{Stamp, UnreadableStamp};
