use async_trait::async_trait;
use time::{Duration, OffsetDateTime};
use transactions::Transaction;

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
    /// How long a session lasts at most, however much it is used, as an account's does.
    pub const LASTS: Duration = Duration::days(30);
    /// How long a session lasts unused, as an account's does.
    pub const IDLE_LASTS: Duration = Duration::days(7);
    /// How much later a session must run out before using it is written down.
    pub const EXTENDED_AT_LEAST: Duration = Duration::hours(1);

    pub fn begun(guest: GuestId, now: OffsetDateTime) -> Self {
        Self {
            guest,
            begun: now,
            until: now + Self::IDLE_LASTS,
        }
    }

    /// When the session runs out once used now: a week later, but no later than thirty days
    /// after it began. None while that is less than an hour past when it runs out already.
    pub fn extended_by_use(&self, now: OffsetDateTime) -> Option<OffsetDateTime> {
        let until = (now + Self::IDLE_LASTS).min(self.begun + Self::LASTS);

        (until - self.until >= Self::EXTENDED_AT_LEAST).then_some(until)
    }

    pub fn is_over(&self, now: OffsetDateTime) -> bool {
        now > self.until
    }
}

/// The guests' sessions, each kept by the digest of its token, never the token itself.
/// Personal data: none beyond the guest's id and when the session began and runs out.
/// Kept so that a guest stays signed in while the session runs.
/// Cleaned up: a session runs out after seven days unused, and 30 days after it began at the latest.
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

    /// Moves when the session runs out to a later time; an earlier one leaves it as it is.
    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        until: OffsetDateTime,
    ) -> Result<(), CatalogError>;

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

    fn a_session() -> GuestSession {
        GuestSession::begun(GuestId::generate(clock::at(1_000)), clock::at(1_000))
    }

    #[test]
    fn a_session_unused_lasts_seven_days_and_is_over_after() {
        // given: a session begun
        let session = a_session();

        // then: it runs until seven days later, and is over just after
        assert_eq!(session.until, clock::at(1_000) + Duration::days(7));
        assert!(!session.is_over(session.until));
        assert!(session.is_over(session.until + Duration::seconds(1)));
    }

    #[test]
    fn a_session_used_runs_out_seven_days_after_its_use_once_an_hour_passed() {
        // given: a session begun
        let session = a_session();

        // expect: a use within the hour is not written down
        assert_eq!(
            session.extended_by_use(clock::at(1_000) + Duration::minutes(59)),
            None
        );
        // and: one two days later runs it out seven days after that
        let used = clock::at(1_000) + Duration::days(2);
        assert_eq!(
            session.extended_by_use(used),
            Some(used + Duration::days(7))
        );
    }

    #[test]
    fn a_session_used_late_runs_out_thirty_days_after_it_began() {
        // given: a session already running until its twenty-ninth day
        let mut session = a_session();
        session.until = clock::at(1_000) + Duration::days(29);

        // when: it is used on its twenty-fifth day
        let until = session.extended_by_use(clock::at(1_000) + Duration::days(25));

        // then: it runs out thirty days after it began
        assert_eq!(until, Some(clock::at(1_000) + Duration::days(30)));
    }
}
