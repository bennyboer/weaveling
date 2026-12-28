use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use futures_timer::Delay;
use futures_util::StreamExt;
use futures_util::future::{AbortRegistration, Abortable};
use futures_util::stream::FuturesUnordered;
use tokio::sync::oneshot;

use crate::Unfinished;

/// A moment on the page's clock.
pub type Instant = web_time::Instant;

/// Runs the future on the page's own loop, beside whatever else runs there.
/// Dropping the task leaves it running, as its answer is then simply not awaited.
pub fn spawn<F>(future: F) -> Task<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let (abort, registration) = futures_util::future::AbortHandle::new_pair();
    let (answering, answer) = oneshot::channel();
    wasm_bindgen_futures::spawn_local(crate::in_the_page::answered(
        future,
        registration,
        answering,
    ));

    Task { answer, abort }
}

async fn answered<F: Future>(
    future: F,
    registration: AbortRegistration,
    answering: oneshot::Sender<F::Output>,
) {
    if let Ok(answer) = Abortable::new(future, registration).await {
        _ = answering.send(answer);
    }
}

/// Does the work at once, as the page has only the one thread.
pub async fn aside<F, T>(work: F) -> Result<T, Unfinished>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    Ok(work())
}

pub async fn sleep(duration: Duration) {
    Delay::new(duration).await;
}

/// Ticks first at once, then each `period`, catching up on the ticks it missed.
pub fn interval(period: Duration) -> Interval {
    Interval {
        next: Instant::now(),
        period,
    }
}

pub struct Task<T> {
    answer: oneshot::Receiver<T>,
    abort: futures_util::future::AbortHandle,
}

impl<T> Task<T> {
    pub fn abort(&self) {
        self.abort.abort();
    }

    /// Whether the task has answered or was aborted.
    pub fn is_finished(&self) -> bool {
        self.abort.is_aborted() || self.answer.is_terminated() || !self.answer.is_empty()
    }

    pub fn abort_handle(&self) -> AbortHandle {
        AbortHandle(self.abort.clone())
    }
}

impl<T> Future for Task<T> {
    type Output = Result<T, Unfinished>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.answer)
            .poll(cx)
            .map(|answered| answered.map_err(|_| Unfinished))
    }
}

/// Aborts a task without holding on to its answer.
pub struct AbortHandle(futures_util::future::AbortHandle);

impl AbortHandle {
    pub fn abort(&self) {
        self.0.abort();
    }
}

/// Tasks run together, each of them aborted when they are dropped.
pub struct Tasks<T>(FuturesUnordered<Task<T>>);

impl<T: Send + 'static> Tasks<T> {
    pub fn new() -> Self {
        Self(FuturesUnordered::new())
    }

    pub fn spawn<F>(&mut self, future: F)
    where
        F: Future<Output = T> + Send + 'static,
    {
        self.0.push(crate::in_the_page::spawn(future));
    }

    /// The answer of the next task to end, or nothing once none are left.
    pub async fn join_next(&mut self) -> Option<Result<T, Unfinished>> {
        self.0.next().await
    }
}

impl<T: Send + 'static> Default for Tasks<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Drop for Tasks<T> {
    fn drop(&mut self) {
        for task in self.0.iter() {
            task.abort();
        }
    }
}

pub struct Interval {
    next: Instant,
    period: Duration,
}

impl Interval {
    pub async fn tick(&mut self) -> Instant {
        let now = Instant::now();
        if self.next > now {
            crate::in_the_page::sleep(self.next - now).await;
        }
        let ticked = self.next;
        self.next = ticked + self.period;

        ticked
    }
}
