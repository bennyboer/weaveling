use ::access::{AccessAuthorizer, KeepsAccess};
use clock::Clock;
use transactions::Transactions;

use crate::error::ReadingsError;
use crate::readings::ReadingsCore;

/// The stored roles decide who may read the work.
impl KeepsAccess for ReadingsCore {
    type Refused = ReadingsError;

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
