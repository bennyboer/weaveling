use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::task::{JoinHandle, JoinSet};

use crate::Unfinished;

/// A moment on tokio's clock, which a test may pause.
pub type Instant = tokio::time::Instant;

/// Runs the future on tokio beside whatever else runs.
/// Dropping the task leaves it running, as its answer is then simply not awaited.
pub fn spawn<F>(future: F) -> Task<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    Task(tokio::spawn(future))
}

/// Does work that holds its thread for long on a thread of its own,
/// so the tasks beside it go on in the meantime.
pub async fn aside<F, T>(work: F) -> Result<T, Unfinished>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Unfinished)
}

pub async fn sleep(duration: Duration) {
    tokio::time::sleep(duration).await;
}

/// Ticks first at once, then each `period`, catching up on the ticks it missed.
pub fn interval(period: Duration) -> Interval {
    Interval(tokio::time::interval(period))
}

pub struct Task<T>(JoinHandle<T>);

impl<T> Task<T> {
    pub fn abort(&self) {
        self.0.abort();
    }

    /// Whether the task has answered or was aborted.
    pub fn is_finished(&self) -> bool {
        self.0.is_finished()
    }

    pub fn abort_handle(&self) -> AbortHandle {
        AbortHandle(self.0.abort_handle())
    }
}

impl<T> Future for Task<T> {
    type Output = Result<T, Unfinished>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|joined| joined.map_err(|_| Unfinished))
    }
}

/// Aborts a task without holding on to its answer.
pub struct AbortHandle(tokio::task::AbortHandle);

impl AbortHandle {
    pub fn abort(&self) {
        self.0.abort();
    }
}

/// Tasks run together, each of them aborted when they are dropped.
pub struct Tasks<T>(JoinSet<T>);

impl<T: Send + 'static> Tasks<T> {
    pub fn new() -> Self {
        Self(JoinSet::new())
    }

    pub fn spawn<F>(&mut self, future: F)
    where
        F: Future<Output = T> + Send + 'static,
    {
        self.0.spawn(future);
    }

    /// The answer of the next task to end, or nothing once none are left.
    pub async fn join_next(&mut self) -> Option<Result<T, Unfinished>> {
        self.0
            .join_next()
            .await
            .map(|joined| joined.map_err(|_| Unfinished))
    }
}

impl<T: Send + 'static> Default for Tasks<T> {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Interval(tokio::time::Interval);

impl Interval {
    pub async fn tick(&mut self) -> Instant {
        self.0.tick().await
    }
}
