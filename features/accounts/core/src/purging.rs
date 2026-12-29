use std::error::Error;

use async_trait::async_trait;
use trash_keeping::{Purge, Trashed};

use crate::{AccountId, AccountsCore, KIND};

/// An account whose thirty days are over is deleted for good.
#[async_trait]
impl Purge for AccountsCore {
    async fn purge_due(&self, trashed: &Trashed) -> Result<(), Box<dyn Error + Send + Sync>> {
        if trashed.kind != KIND.as_str() {
            return Err(format!("accounts keep no {} in their trash", trashed.kind).into());
        }
        let account: AccountId = trashed
            .id
            .parse()
            .map_err(|_| format!("{} is no account's id", trashed.id))?;

        Ok(self.sweep(&account).await?)
    }
}
