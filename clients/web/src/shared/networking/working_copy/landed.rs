use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::shared::networking::http::ApiError;

/// Where the answer to one intent lands, and the waker of whoever waits for it.
#[derive(Default)]
pub(super) struct Landing {
    landed: RefCell<Option<Result<(), ApiError>>>,
    waker: RefCell<Option<Waker>>,
}

impl Landing {
    pub(super) fn land(&self, landed: Result<(), ApiError>) {
        *self.landed.borrow_mut() = Some(landed);
        if let Some(waker) = self.waker.borrow_mut().take() {
            waker.wake();
        }
    }
}

/// An answer that someone waits for, held by its working copy.
///
/// If it is dropped with the copy before the server answered, for example because its item was dropped, it resolves as refused.
/// This way, the caller never waits forever.
pub(super) struct Lander(pub(super) Rc<Landing>);

impl Drop for Lander {
    fn drop(&mut self) {
        if self.0.landed.borrow().is_none() {
            self.0.land(Err(ApiError::Unexpected));
        }
    }
}

/// Resolves once the server answered an intent.
/// It tells whether the intent was accepted, or why it was refused.
pub struct Landed(pub(super) Rc<Landing>);

impl Landed {
    pub(super) fn refused(failure: ApiError) -> Self {
        let landing = Landing::default();
        landing.land(Err(failure));

        Self(Rc::new(landing))
    }
}

impl Future for Landed {
    type Output = Result<(), ApiError>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let landed = self.0.landed.borrow().clone();
        match landed {
            Some(landed) => Poll::Ready(landed),
            None => {
                *self.0.waker.borrow_mut() = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}
