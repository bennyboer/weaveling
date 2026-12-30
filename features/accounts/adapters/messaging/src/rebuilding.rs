use accounts_core::AccountsCore;
use async_trait::async_trait;
use inbox::KeptHandler;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueAccountsListener;

/// The name the list of accounts is rebuilt under.
pub const ACCOUNT_CATALOG: &str = "account-catalog";

/// The shape of the list of accounts. Raise it with each change to what the list keeps,
/// so the list is rebuilt once the version runs.
pub const ACCOUNT_CATALOG_SHAPE: u32 = 0;

/// The list of accounts rebuilt from the streams of the accounts.
/// What each account is in each project is a copy the members tell, so it is not rebuilt here.
pub struct AccountCatalogRebuild {
    accounts: AccountsCore,
}

impl AccountCatalogRebuild {
    pub fn new(accounts: AccountsCore) -> Self {
        Self { accounts }
    }
}

#[async_trait]
impl Rebuild for AccountCatalogRebuild {
    fn named(&self) -> &'static str {
        ACCOUNT_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueAccountsListener::NAME]
    }

    fn shape(&self) -> u32 {
        ACCOUNT_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.accounts.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .accounts
            .account_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .accounts
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.accounts.recatalogue(id).await?)
    }
}
