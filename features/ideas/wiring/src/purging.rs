use std::error::Error;

use async_trait::async_trait;
use ideas_core::{IdeasCore, KIND};
use trash_keeping::{Purge, Trashed};

pub struct IdeasPurge {
    ideas: IdeasCore,
}

impl IdeasPurge {
    pub fn of(ideas: IdeasCore) -> Self {
        Self { ideas }
    }
}

#[async_trait]
impl Purge for IdeasPurge {
    async fn purge(&self, trashed: &Trashed) -> Result<(), Box<dyn Error + Send + Sync>> {
        if trashed.kind != KIND.as_str() {
            return Err(format!("ideas keep no {} in their trash", trashed.kind).into());
        }

        Ok(self.ideas.purge(&trashed.id).await?)
    }
}
