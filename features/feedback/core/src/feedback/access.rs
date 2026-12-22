use ::access::{AccessAuthorizer, KeepsAccess};
use clock::Clock;
use transacting::Transactions;

use crate::error::FeedbackError;
use crate::feedback::FeedbackCore;

/// The stored roles decide who may read, work through and delete feedback.
impl KeepsAccess for FeedbackCore {
    type Refused = FeedbackError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
