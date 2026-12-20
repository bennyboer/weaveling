use accounts_support::{AccountNameCatalog, KeepsAccountNames};
use transacting::Transactions;

use crate::error::GuestsError;
use crate::guests::GuestsCore;

/// The names accounts signed up with tell whoever follows a link who shares it.
impl KeepsAccountNames for GuestsCore {
    type Refused = GuestsError;

    fn kept_names(&self) -> &dyn AccountNameCatalog {
        &*self.names
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}
