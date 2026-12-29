use accounts_support::{KeepsAccountNames, KnownAccounts};
use transactions::Transactions;

use crate::error::ReadingsError;
use crate::readings::ReadingsCore;

/// The names accounts signed up with name whoever made a reading copy.
impl KeepsAccountNames for ReadingsCore {
    type Refused = ReadingsError;

    fn kept_accounts(&self) -> &dyn KnownAccounts {
        &*self.accounts.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}
