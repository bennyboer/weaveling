use eventsourcing::{AccountId, AggregateId, ServiceError};
use time::OffsetDateTime;

use crate::catalog::GuestSummary;
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::subject::Subject;

/// A subject an account joined as itself, as it finds it among what is shared with it:
/// its name, who shared it, until when it is open for feedback, and when the account joined it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedSubject {
    pub subject: Subject,
    pub subject_name: String,
    /// The name of whoever issued the invitation it was joined by; none once their account is gone.
    pub shared_by: Option<String>,
    pub open_until: Option<OffsetDateTime>,
    pub joined_at: OffsetDateTime,
}

impl GuestsCore {
    /// What an account joined as itself, the latest joined first; a subject gone is left out,
    /// while one closed for feedback stays, to be read.
    // TODO G7b3: the name of the work each subject is of.
    pub async fn joined_by(&self, account: &AccountId) -> Result<Vec<JoinedSubject>, GuestsError> {
        let mut found = Vec::new();
        for joined in self.guests.joined_by(account).await? {
            let Some(known) = self.subjects.known(&joined.subject).await? else {
                continue;
            };
            let shared_by = match self.invitation_issuer(&joined).await? {
                Some(issuer) => self.names.name_of(&issuer).await?,
                None => None,
            };
            found.push(JoinedSubject {
                subject_name: self
                    .subjects
                    .name_of(&joined.subject)
                    .await?
                    .unwrap_or_default(),
                subject: joined.subject,
                shared_by,
                open_until: known.open_until,
                joined_at: joined.joined_at,
            });
        }

        Ok(found)
    }

    /// The account that issued the invitation a guest joined by; none once the invitation is forgotten.
    async fn invitation_issuer(
        &self,
        joined: &GuestSummary,
    ) -> Result<Option<AccountId>, GuestsError> {
        match self
            .invitation_events
            .latest(&AggregateId::from(&joined.invitation))
            .await
        {
            Ok(standing) => Ok(standing.state.issued().issued_by.clone()),
            Err(ServiceError::NotFound { .. }) => Ok(None),
            Err(failure) => Err(failure.into()),
        }
    }
}
