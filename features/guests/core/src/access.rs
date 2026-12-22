use ::access::{AccessAuthorizer, KeepsAccess};
use clock::Clock;
use transacting::Transactions;

use crate::error::GuestsError;
use crate::guests::GuestsCore;

/// The stored roles decide who may share the project's subjects by links.
impl KeepsAccess for GuestsCore {
    type Refused = GuestsError;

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
