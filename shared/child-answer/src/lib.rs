mod asking;
mod attached;
pub mod common_directory;
mod detached;
pub mod git_environment;
pub mod main_checkout;
pub mod revision;
pub mod search_path;
pub mod stop_gate;
pub mod uncommitted;
pub mod worktree;

#[cfg(test)]
mod seeders;

pub use asking::{Answered, CouldNotAsk, NotText, Refused, ask, ask_feeding};
pub use attached::spawn_attached;
pub use detached::spawn_detached;
