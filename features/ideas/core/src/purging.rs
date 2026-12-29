use std::error::Error;

use async_trait::async_trait;
use trash_keeping::{Purge, Trashed};

use crate::{IdeasCore, KIND};

#[async_trait]
impl Purge for IdeasCore {
    async fn purge_due(&self, trashed: &Trashed) -> Result<(), Box<dyn Error + Send + Sync>> {
        if trashed.kind != KIND.as_str() {
            return Err(format!("ideas keep no {} in their trash", trashed.kind).into());
        }

        Ok(self.purge(&trashed.id).await?)
    }
}
