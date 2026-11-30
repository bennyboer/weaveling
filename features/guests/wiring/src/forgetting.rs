use std::error::Error;
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use guests_core::GuestsCore;

/// How many invitations are forgotten at once, before the chore asks for more.
const AT_MOST_EACH_ROUND: usize = 100;

/// Once an hour, deletes the invitations that ended long enough ago: withdrawn, or to a subject that closed.
pub struct DeleteEndedGuestInvitations {
    guests: GuestsCore,
}

impl DeleteEndedGuestInvitations {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Chore for DeleteEndedGuestInvitations {
    fn named(&self) -> &'static str {
        "delete-ended-guest-invitations"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let deleted = self.guests.delete_ended(AT_MOST_EACH_ROUND).await?;

        Ok(u64::try_from(deleted)?)
    }
}

/// Once an hour, forgets whole the invitations deleted long enough ago.
pub struct ForgetDeletedGuestInvitations {
    guests: GuestsCore,
}

impl ForgetDeletedGuestInvitations {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Chore for ForgetDeletedGuestInvitations {
    fn named(&self) -> &'static str {
        "forget-deleted-guest-invitations"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let forgotten = self.guests.forget_deleted(AT_MOST_EACH_ROUND).await?;

        Ok(u64::try_from(forgotten)?)
    }
}
