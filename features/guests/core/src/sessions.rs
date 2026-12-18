use eventsourcing::{Agent, AggregateId, ServiceError};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::error::GuestsError;
use crate::guest::Joining;
use crate::guest_session::GuestSession;
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::secrets::{GuestSessionDigest, GuestSessionToken};
use crate::subject::Subject;

/// The guest a session holds while it runs: who they are, how they joined, and the session they act through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedInGuest {
    pub guest: GuestId,
    pub joined: Joining,
    pub session: GuestSessionDigest,
}

impl GuestId {
    /// The guest as the agent of what they do.
    pub fn acting(&self) -> Agent {
        Agent::Guest(self.to_string().into())
    }
}

impl GuestsCore {
    /// Begins a session for the guest, within the transaction; its token is told this once.
    pub(crate) async fn begin_session(
        &self,
        transaction: &mut Transaction,
        guest: GuestId,
    ) -> Result<GuestSessionToken, GuestsError> {
        let token = GuestSessionToken::drawn();
        self.sessions
            .open(
                transaction,
                &token.digest(),
                &GuestSession::begun(guest, self.clock.now()),
            )
            .await?;

        Ok(token)
    }

    /// The guest signed in through the session the token holds, while it runs.
    /// A session that ran out, ended, or was never begun lets nobody act, nor does one of a guest shut out,
    /// until they are let back in. Using it so moves when it runs out to a week later,
    /// though no further than thirty days after it began.
    pub async fn signed_in_guest(
        &self,
        token: &GuestSessionToken,
    ) -> Result<SignedInGuest, GuestsError> {
        let digest = token.digest();
        let session = self
            .sessions
            .find(&digest)
            .await?
            .filter(|session| !session.is_over(self.clock.now()))
            .ok_or(GuestsError::NoSession)?;
        let guest = match self
            .guest_events
            .latest(&AggregateId::from(&session.guest))
            .await
        {
            Ok(standing) => standing.state,
            Err(ServiceError::NotFound { .. }) => return Err(GuestsError::NoSession),
            Err(failure) => return Err(failure.into()),
        };

        if guest.is_shut_out() {
            return Err(GuestsError::ShutOut);
        }
        if let Some(until) = session.extended_by_use(self.clock.now()) {
            transacting::retrying!(&*self.transactions, |transaction| {
                self.sessions.extend(transaction, &digest, until).await?;

                Ok::<_, GuestsError>(())
            })?;
        }

        Ok(SignedInGuest {
            guest: session.guest,
            joined: guest.joined().clone(),
            session: digest,
        })
    }

    /// The name of what a guest reads, as last heard; empty while it was never named.
    pub async fn subject_name(&self, subject: &Subject) -> Result<String, GuestsError> {
        Ok(self.subjects.name_of(subject).await?.unwrap_or_default())
    }

    /// Ends the session the token holds, the guest's others left as they are; the token lets nobody act any more.
    pub async fn end_session(&self, token: &GuestSessionToken) -> Result<(), GuestsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.sessions.end(transaction, &token.digest()).await?;

            Ok::<_, GuestsError>(())
        })
    }

    /// Forgets no more than asked of the sessions that ran out before a time, the oldest first; it answers how many.
    pub async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            Ok::<_, GuestsError>(
                self.sessions
                    .forget_run_out_before(transaction, before, at_most)
                    .await?,
            )
        })
    }
}
