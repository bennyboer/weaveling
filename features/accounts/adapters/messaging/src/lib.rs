mod holdings;
mod publishing;
mod rebuilding;
mod ticketing;
mod trashing;

pub use holdings::RememberProjectMembersListener;
pub use publishing::message_for;
pub use rebuilding::{ACCOUNT_CATALOG, ACCOUNT_CATALOG_SHAPE, AccountCatalogRebuild};
pub use ticketing::KeepInvitationTicketsListener;
pub use trashing::{PROJECT_TRASH, RememberTrashedProjectsListener};

use accounts_contract::EVERY_ACCOUNT;
use accounts_core::{AccountId, AccountsCore};
use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transactions::Transaction;

pub struct CatalogueAccountsListener {
    accounts: AccountsCore,
}

impl CatalogueAccountsListener {
    pub fn new(accounts: AccountsCore) -> Self {
        Self { accounts }
    }
}

#[async_trait]
impl KeptHandler for CatalogueAccountsListener {
    const NAME: &'static str = "catalogue-account";
    const LISTENS_TO: &'static [&'static str] = &[EVERY_ACCOUNT];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        Ok(self
            .accounts
            .catalogue(
                Some(transaction),
                &eventpublishing::aggregate_in::<AccountId>(message)?,
            )
            .await?)
    }
}
