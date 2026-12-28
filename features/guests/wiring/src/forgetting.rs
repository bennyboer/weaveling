use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use clock::Clock;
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

/// Once an hour, settles the shut-outs that stood long enough not to be undone as a mistake.
pub struct SettleGuestsShutOuts {
    guests: GuestsCore,
}

impl SettleGuestsShutOuts {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Chore for SettleGuestsShutOuts {
    fn named(&self) -> &'static str {
        "settle-guests-shut-outs"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let settled = self.guests.settle_shut_outs(AT_MOST_EACH_ROUND).await?;

        Ok(u64::try_from(settled)?)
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

/// How many invitations waiting for their subject are dropped at once.
const PENDING_EACH_ROUND: u64 = 100;

/// Every ten minutes, drops the people invited to a subject that was not heard of within an hour.
pub struct DropPendingGuestInvitations {
    guests: GuestsCore,
}

impl DropPendingGuestInvitations {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Chore for DropPendingGuestInvitations {
    fn named(&self) -> &'static str {
        "drop-pending-guest-invitations"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(10 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        Ok(self
            .guests
            .drop_pending_invitations(PENDING_EACH_ROUND)
            .await?)
    }
}

/// Once a day, forgets whole the known guests without a guest left who were last contacted long enough ago.
pub struct ForgetUncontactedKnownGuests {
    guests: GuestsCore,
}

impl ForgetUncontactedKnownGuests {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Chore for ForgetUncontactedKnownGuests {
    fn named(&self) -> &'static str {
        "forget-uncontacted-known-guests"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(24 * 60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        Ok(self
            .guests
            .forget_uncontacted_known_guests(u64::try_from(AT_MOST_EACH_ROUND)?)
            .await?)
    }
}

/// Once a day, forgets the guests without an account whose last request was 90 days ago or more,
/// then withdraws the invitations made as long ago that no guest is left of.
pub struct ForgetInactiveGuests {
    guests: GuestsCore,
}

impl ForgetInactiveGuests {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Chore for ForgetInactiveGuests {
    fn named(&self) -> &'static str {
        "forget-inactive-guests"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(24 * 60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let forgotten = self
            .guests
            .forget_inactive_guests(AT_MOST_EACH_ROUND)
            .await?;
        let withdrawn = self
            .guests
            .withdraw_unused_invitations(AT_MOST_EACH_ROUND)
            .await?;

        Ok(u64::try_from(forgotten + withdrawn)?)
    }
}

/// How many sessions are forgotten in each transaction.
const SESSIONS_EACH_BATCH: u64 = 500;

/// How long a session is kept after it ran out, as an account's is.
/// So a guest whose session ran out a little ago is told so, rather than that it does not exist.
const KEPT_AFTER_RUNNING_OUT: time::Duration = time::Duration::days(1);

/// Every hour, forgets the guests' sessions that ran out a day ago or more, a batch at a time until none is left.
/// Nothing else ever deletes them.
pub struct ForgetRunOutGuestSessions {
    guests: GuestsCore,
    clock: Arc<dyn Clock>,
}

impl ForgetRunOutGuestSessions {
    pub fn new(guests: GuestsCore, clock: Arc<dyn Clock>) -> Self {
        Self { guests, clock }
    }
}

#[async_trait]
impl Chore for ForgetRunOutGuestSessions {
    fn named(&self) -> &'static str {
        "forget-run-out-guest-sessions"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let before = self.clock.now() - KEPT_AFTER_RUNNING_OUT;
        let mut forgotten = 0;

        loop {
            let batch = self
                .guests
                .forget_sessions_run_out_before(before, SESSIONS_EACH_BATCH)
                .await?;
            forgotten += batch;
            if batch < SESSIONS_EACH_BATCH {
                return Ok(forgotten);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use clock::FixedClock;
    use guests_core::{GuestId, GuestSession, GuestSessionToken};
    use messaging::FakePublisher;
    use wiring::{Context, Feature, Messaging, Secrets};

    use super::*;
    use crate::GuestsFeature;

    #[tokio::test]
    async fn every_session_run_out_a_day_ago_is_forgotten_in_one_round_and_a_later_one_kept() {
        // given: 1,200 sessions that ran out more than a day ago, and one that ran out an hour ago
        let now = clock::at(100 * 24 * 60 * 60);
        let clock = Arc::new(FixedClock::new(now));
        let context = Context {
            with_accounts: true,
            clock: clock.clone(),
            messaging: Messaging::in_process(Arc::new(FakePublisher::default())),
            secrets: Secrets::drawn(),
        };
        let ports = GuestsFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let begun_for_running_out_at = |at| GuestSession {
            guest: GuestId::generate(now),
            begun: at - GuestSession::LASTS,
            until: at,
        };
        let mut transaction = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        for _ in 0..1_200 {
            ports
                .sessions
                .open(
                    &mut transaction,
                    &GuestSessionToken::drawn().digest(),
                    &begun_for_running_out_at(now - time::Duration::days(2)),
                )
                .await
                .expect("opening should succeed");
        }
        let lately = GuestSessionToken::drawn();
        ports
            .sessions
            .open(
                &mut transaction,
                &lately.digest(),
                &begun_for_running_out_at(now - time::Duration::hours(1)),
            )
            .await
            .expect("opening should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // when: the chore is done once
        let forgotten = ForgetRunOutGuestSessions::new(crate::core(&ports, &context), clock)
            .carry_out()
            .await
            .expect("the chore should succeed");

        // then: all 1,200 are forgotten, more than one batch, and the one run out lately is kept a while
        assert_eq!(forgotten, 1_200);
        assert!(
            ports
                .sessions
                .find(&lately.digest())
                .await
                .expect("finding should succeed")
                .is_some()
        );
    }
}
