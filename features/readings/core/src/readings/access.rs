use ::access::{KeepsAccess, KeptAccess};
use clock::Clock;
use transacting::Transactions;

use crate::error::ReadingsError;
use crate::readings::ReadingsCore;

/// The stored roles decide who may read the book.
impl KeepsAccess for ReadingsCore {
    type Refused = ReadingsError;

    fn kept_access(&self) -> &KeptAccess {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
