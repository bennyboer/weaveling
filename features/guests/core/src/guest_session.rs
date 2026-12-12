use async_trait::async_trait;
use time::{Duration, OffsetDateTime};
use transacting::Transaction;

use crate::catalog::CatalogError;
use crate::id::GuestId;
use crate::secrets::GuestSessionDigest;

/// A guest's session: begun when they joined or came back through their own link,
/// it lets them act as themselves until it runs out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSession {
    pub guest: GuestId,
    pub begun: OffsetDateTime,
    pub until: OffsetDateTime,
}

impl GuestSession {
    /// How long a session lasts once begun, as an account's does.
    pub const LASTS: Duration = Duration::days(30);

    pub fn begun(guest: GuestId, now: OffsetDateTime) -> Self {
        Self {
            guest,
            begun: now,
            until: now + Self::LASTS,
        }
    }

    pub fn is_over(&self, now: OffsetDateTime) -> bool {
        now > self.until
    }
}

/// The guests' sessions, each kept by the digest of its token, never the token itself.
/// Personal data: none beyond the guest's id and when the session began and runs out.
/// Kept so that a guest stays signed in while the session runs.
/// Cleaned up: a session runs out 30 days after it began.
/// `forget-run-out-guest-sessions` forgets it a day after it ran out.
/// Signing out ends it at once. A guest's sessions also end when the guest is forgotten.
#[async_trait]
pub trait GuestSessions: Send + Sync {
    /// Keeps a session begun, by the digest of its token.
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        session: &GuestSession,
    ) -> Result<(), CatalogError>;

    /// The session whose token has the digest; none if it ended or was never begun.
    async fn find(&self, digest: &GuestSessionDigest)
    -> Result<Option<GuestSession>, CatalogError>;

    /// Ends the session, so its token lets nobody act any more.
    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
    ) -> Result<(), CatalogError>;

    /// Ends the guest's sessions, all but the one kept, if one is; only its token lets them act any more.
    async fn end_those_of(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        keeping: Option<&GuestSessionDigest>,
    ) -> Result<(), CatalogError>;

    /// Forgets no more than asked of the sessions that ran out before a time, the oldest first; it answers how many.
    async fn forget_run_out_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_lasts_thirty_days_and_is_over_after() {
        // given: a session begun
        let session = GuestSession::begun(GuestId::generate(clock::at(1_000)), clock::at(1_000));

        // then: it runs until thirty days later, and is over just after
        assert_eq!(session.until, clock::at(1_000) + Duration::days(30));
        assert!(!session.is_over(session.until));
        assert!(session.is_over(session.until + Duration::seconds(1)));
    }
}
