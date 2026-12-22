use accounts_support::{KeepsAccountNames, KnownAccounts};
use transacting::Transactions;

use crate::error::GuestsError;
use crate::guests::GuestsCore;

/// The names accounts signed up with tell whoever follows a link who shares it.
impl KeepsAccountNames for GuestsCore {
    type Refused = GuestsError;

    fn kept_accounts(&self) -> &dyn KnownAccounts {
        &*self.accounts.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}
