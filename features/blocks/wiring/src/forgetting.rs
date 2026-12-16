use std::error::Error;
use std::time::Duration;

use async_trait::async_trait;
use blocks_core::BlocksCore;
use chores::Chore;

const AT_MOST_EACH_ROUND: usize = 100;

/// Forgets whole the blocks by an address lifted 90 days ago or longer.
pub struct ForgetOldLiftedBlocks {
    blocks: BlocksCore,
}

impl ForgetOldLiftedBlocks {
    pub fn new(blocks: BlocksCore) -> Self {
        Self { blocks }
    }
}

#[async_trait]
impl Chore for ForgetOldLiftedBlocks {
    fn named(&self) -> &'static str {
        "forget-old-lifted-blocks"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let forgotten = self
            .blocks
            .forget_old_lifted_blocks(AT_MOST_EACH_ROUND)
            .await?;

        Ok(u64::try_from(forgotten)?)
    }
}
