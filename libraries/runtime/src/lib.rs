#[cfg(not(served))]
mod in_the_page;
#[cfg(served)]
mod served;

use thiserror::Error;

#[cfg(not(served))]
pub use in_the_page::{AbortHandle, Instant, Interval, Task, Tasks, aside, interval, sleep, spawn};
#[cfg(served)]
pub use served::{AbortHandle, Instant, Interval, Task, Tasks, aside, interval, sleep, spawn};

/// A task that ended without its answer, because it was aborted or it panicked.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("the task ended without its answer")]
pub struct Unfinished;

#[cfg(test)]
mod tests;
