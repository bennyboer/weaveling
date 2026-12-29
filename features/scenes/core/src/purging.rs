use std::error::Error;

use async_trait::async_trait;
use trash_keeping::{Purge, Trashed};

use crate::{KIND, ScenesCore};

#[async_trait]
impl Purge for ScenesCore {
    async fn purge_due(&self, trashed: &Trashed) -> Result<(), Box<dyn Error + Send + Sync>> {
        if trashed.kind != KIND {
            return Err(format!("scenes keep no {} in their trash", trashed.kind).into());
        }

        Ok(self.purge(&trashed.id).await?)
    }
}
