use std::error::Error;

use async_trait::async_trait;
use scenes_core::{KIND, ScenesCore};
use trash_keeping::{Purge, Trashed};

pub struct ScenesPurge {
    scenes: ScenesCore,
}

impl ScenesPurge {
    pub fn of(scenes: ScenesCore) -> Self {
        Self { scenes }
    }
}

#[async_trait]
impl Purge for ScenesPurge {
    async fn purge(&self, trashed: &Trashed) -> Result<(), Box<dyn Error + Send + Sync>> {
        if trashed.kind != KIND {
            return Err(format!("scenes keep no {} in their trash", trashed.kind).into());
        }

        Ok(self.scenes.purge(&trashed.id).await?)
    }
}
