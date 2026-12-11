use eventsourcing::{Agent, AggregateId, ServiceError};

use crate::catalog::GuestSummary;
use crate::coming_back::CameBack;
use crate::error::GuestsError;
use crate::guest::GuestCommand;
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::secrets::OneTimeToken;

impl GuestsCore {
    /// Issues a one-time token for a mail to sign the guest in with, once, within a week.
    /// The token is told only here and kept as its digest; a guest who joined as an account is issued none.
    pub async fn issue_one_time_token(&self, guest: &GuestId) -> Result<OneTimeToken, GuestsError> {
        let token = OneTimeToken::drawn(*guest);
        let issuing = GuestCommand::IssueOneTimeToken(token.digest());

        transacting::retrying!(&*self.transactions, |transaction| {
            match self
                .guest_events
                .execute(
                    transaction,
                    &AggregateId::from(guest),
                    issuing.clone(),
                    &Agent::System,
                )
                .await
            {
                Ok(_) => Ok(()),
                Err(ServiceError::NotFound { .. }) => Err(GuestsError::GuestNotThere),
                Err(failure) => Err(GuestsError::from(failure)),
            }
        })?;

        Ok(token)
    }

    /// The guest the one-time token names, signed in once, with a session begun in the same transaction
    /// the token is used in. A token not issued, used already, run out, or naming no guest leads nowhere;
    /// a guest shut out is told so, and the token is kept for when they are let back in.
    pub async fn sign_in_once(&self, token: &str) -> Result<CameBack, GuestsError> {
        let token = OneTimeToken::given(token).ok_or(GuestsError::GuestNotThere)?;
        let (guest, digest) = (*token.guest(), token.digest());
        let key = AggregateId::from(&guest);

        let (summary, session) = transacting::retrying!(&*self.transactions, |transaction| {
            let standing = match self.guest_events.latest_within(transaction, &key).await {
                Ok(standing) => standing,
                Err(ServiceError::NotFound { .. }) => return Err(GuestsError::GuestNotThere),
                Err(failure) => return Err(GuestsError::from(failure)),
            };
            if !standing
                .state
                .one_time_token_valid_at(&digest, self.clock.now())
            {
                return Err(GuestsError::GuestNotThere);
            }
            if standing.state.is_shut_out() {
                return Err(GuestsError::ShutOut);
            }
            self.guest_events
                .execute(
                    transaction,
                    &key,
                    GuestCommand::UseOneTimeToken(digest.clone()),
                    &guest.acting(),
                )
                .await?;
            let session = self.session_begun(transaction, guest).await?;

            Ok((
                GuestSummary::of(guest, standing.version, &standing.state),
                session,
            ))
        })?;
        let subject_name = self
            .subjects
            .name_of(&summary.subject)
            .await?
            .unwrap_or_default();

        Ok(CameBack {
            guest: summary,
            subject_name,
            session,
        })
    }
}
