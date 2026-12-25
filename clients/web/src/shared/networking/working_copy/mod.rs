/// The working copy of one aggregate.
mod aggregate;
/// Changes reported before the versions in between, kept until those arrive.
mod ahead;
#[cfg(test)]
mod ahead_tests;
/// The changes reported about one aggregate, put back in the order of their versions.
mod in_order;
/// The author's intents not answered yet, sent one at a time.
mod intent_queue;
#[cfg(test)]
mod intent_queue_tests;
/// The answer to an intent that someone waits for.
mod landed;
/// A list of aggregates, each kept in its own working copy.
mod list;
/// What a change reported by the server does to what is held.
mod told;
#[cfg(test)]
mod told_tests;

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::shared::networking::http::ApiError;

pub use aggregate::WorkingCopy;
pub use in_order::InOrder;
pub use landed::Landed;
pub use list::{Awaited, WorkingCopies};
#[cfg(test)]
pub use told::told_about;
pub use told::{Heard, Told};

type Answer<A> = Pin<Box<dyn Future<Output = Result<A, ApiError>>>>;
type Failing = Rc<dyn Fn(ApiError)>;

/// An aggregate as the server confirmed it, with its current version.
pub trait Versioned: Clone + Send + Sync + 'static {
    fn version(&self) -> u64;
}

/// A change the author wants to make to an aggregate.
///
/// It is shown at once and sent when its turn comes.
/// Until the server accepts or refuses it, it is laid over the confirmed state.
/// It is not the same as a change reported by the server, which is confirmed and has a version.
pub trait Intent<A>: Clone + Send + Sync + 'static {
    fn lay_over(&self, on: &mut A);

    /// Merges this intent with the one waiting before it, if the newer one makes sending the older one unnecessary.
    /// For example, a card moved twice is sent only once, with its final position.
    fn merged_after(&self, earlier: &Self) -> Option<Self>;

    /// Checks whether this intent still makes sense on the version it is about to be sent on.
    /// It is checked before every send.
    /// An intent that no longer fits is refused with the returned error and not tried again.
    fn still_fits(&self, _on: &A) -> Result<(), ApiError> {
        Ok(())
    }
}
