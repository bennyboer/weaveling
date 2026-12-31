use std::error::Error;
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use outline_core::OutlinesCore;

/// How many outlines forget their removed sections together, before the chore asks for more.
const DUE_EACH_BATCH: usize = 100;

/// Once an hour, has the outlines forget the sections they removed 30 days ago or longer,
/// and compacts their events, so that the titles of those sections are gone.
pub struct ForgetRemovedSections {
    outlines: OutlinesCore,
}

impl ForgetRemovedSections {
    pub fn new(outlines: OutlinesCore) -> Self {
        Self { outlines }
    }
}

#[async_trait]
impl Chore for ForgetRemovedSections {
    fn named(&self) -> &'static str {
        "forget-removed-sections"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    /// Asks again while a whole batch was due.
    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let mut looked_at = 0;

        loop {
            let batch = self
                .outlines
                .forget_removed_sections(DUE_EACH_BATCH)
                .await?;
            looked_at += batch;
            if batch < DUE_EACH_BATCH as u64 {
                return Ok(looked_at);
            }
        }
    }
}
