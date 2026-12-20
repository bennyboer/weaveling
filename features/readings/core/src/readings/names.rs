use accounts_support::{AccountNameCatalog, KeepsAccountNames};
use transacting::Transactions;

use crate::error::ReadingsError;
use crate::readings::ReadingsCore;

/// The names accounts signed up with name whoever made a reading copy.
impl KeepsAccountNames for ReadingsCore {
    type Refused = ReadingsError;

    fn kept_names(&self) -> &dyn AccountNameCatalog {
        &*self.names
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}
