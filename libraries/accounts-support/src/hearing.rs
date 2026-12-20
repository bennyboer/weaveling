use std::error::Error;

use async_trait::async_trait;
use eventsourcing::AccountId;
use time::OffsetDateTime;
use transacting::{Failure, LostRace, Transaction, Transactions};

use crate::{AccountNameCatalog, AccountNameError};

/// The names a feature's core hears from the accounts.
///
/// A feature's listener of the accounts calls these methods.
/// This way every feature hears the names in the same way.
#[async_trait]
pub trait HearsAccountNames: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// Keeps the name an account signed up with.
    async fn remember_account_name(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        name: &str,
    ) -> Result<(), Self::Refused>;

    /// Forgets the name of an account that was deleted at a time.
    async fn forget_account_name(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), Self::Refused>;
}

/// A feature's core that keeps the names of the accounts.
///
/// It hands over where it keeps the names and its transactions.
/// Then it hears every name through them in the same way, so no core writes the hearing again.
pub trait KeepsAccountNames: Send + Sync {
    /// The core's own refusal, which a failure of the names or of a transaction becomes.
    type Refused: Error + From<AccountNameError> + From<Failure> + LostRace + Send + Sync + 'static;

    fn kept_names(&self) -> &dyn AccountNameCatalog;

    fn transactions(&self) -> &dyn Transactions;
}

#[async_trait]
impl<T: KeepsAccountNames> HearsAccountNames for T {
    type Refused = T::Refused;

    /// Keeps the name an account signed up with, unless the account is deleted.
    async fn remember_account_name(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        name: &str,
    ) -> Result<(), T::Refused> {
        transacting::joining!(self.transactions(), within, |transaction| {
            self.kept_names()
                .remember_name(transaction, account, name)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    /// Forgets a deleted account's name, and lays a tombstone at the time it was deleted.
    async fn forget_account_name(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), T::Refused> {
        transacting::joining!(self.transactions(), within, |transaction| {
            self.kept_names()
                .forget_name(transaction, account, at)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }
}
