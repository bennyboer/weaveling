use std::error::Error;
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use notifications_core::NotificationsCore;

const AT_MOST_EACH_ROUND: usize = 100;

/// Every five minutes, records the mail claims no sender recorded within an hour as not delivered.
pub struct RecordClaimsHeldTooLong {
    notifications: NotificationsCore,
}

impl RecordClaimsHeldTooLong {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl Chore for RecordClaimsHeldTooLong {
    fn named(&self) -> &'static str {
        "record-claims-held-too-long"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(5 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let recorded = self
            .notifications
            .record_claims_held_too_long(AT_MOST_EACH_ROUND)
            .await?;

        Ok(u64::try_from(recorded)?)
    }
}
