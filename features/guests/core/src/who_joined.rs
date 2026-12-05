use eventsourcing::Agent;
use time::OffsetDateTime;

use crate::error::GuestsError;
use crate::guest::Joiner;
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::invitation::Purpose;
use crate::subject::Subject;

/// Someone who joined a subject, as its owners and authors find them: their name, whether they joined with an account
/// or left an address to be reached by, what the link they came through was for, and when they joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedGuest {
    pub guest: GuestId,
    /// The name they go by, or an account's; none once that account is deleted.
    pub name: Option<String>,
    pub with_account: bool,
    pub left_email: bool,
    pub through: Purpose,
    pub joined_at: OffsetDateTime,
}

impl GuestsCore {
    /// Who joined a subject, for an owner or an author of its project, the first to join first;
    /// someone who may not read the project is told it is not there.
    // TODO G8c: since when each one is shut out.
    pub async fn guests_on(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<Vec<JoinedGuest>, GuestsError> {
        let known = self.known_subject(subject).await?;
        self.assert_owner_or_author_of_project(agent, &known.project, GuestsError::SubjectNotThere)
            .await?;

        let mut found = Vec::new();
        for joined in self.guests.guests_on(subject).await? {
            let name = match &joined.who {
                Joiner::Account(account) => self.names.name_of(account).await?,
                Joiner::Named { name, .. } => Some(name.as_str().to_owned()),
            };
            found.push(JoinedGuest {
                guest: joined.id,
                name,
                with_account: joined.who.account().is_some(),
                left_email: joined.who.email().is_some(),
                through: joined.through,
                joined_at: joined.joined_at,
            });
        }

        Ok(found)
    }
}
