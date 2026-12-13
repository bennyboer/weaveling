use email::EmailAddress;
use eventsourcing::{Agent, AggregateId, ServiceError};
use time::OffsetDateTime;

use crate::catalog::{GuestSummary, KnownProjectGuestSummary};
use crate::error::GuestsError;
use crate::guest::{Joiner, Through};
use crate::guests::GuestsCore;
use crate::id::KnownProjectGuestId;
use crate::known_project_guest::{KnownProjectGuest, KnownProjectGuestCommand};
use crate::subject::Subject;

/// Someone a project's owners and authors may invite again, as they find them in the share dialog.
/// The address is told only where owners or authors invited it themselves, never one a guest typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownGuest {
    pub id: KnownProjectGuestId,
    /// The name they last joined with, or an account's; none once that account is deleted.
    pub name: Option<String>,
    pub with_account: bool,
    /// What they joined, the first joined first.
    pub subjects: Vec<Subject>,
    pub last_contacted_at: OffsetDateTime,
    pub invited_address: Option<EmailAddress>,
}

impl GuestsCore {
    /// The known guests of the project a subject belongs to, for its owners and authors.
    /// Only those who can be reached are listed: an account, or someone who allowed to be invited again.
    /// Someone who may not see the project is told the subject is not there.
    pub async fn known_guests_around(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<Vec<KnownGuest>, GuestsError> {
        let project = self.known_subject(subject).await?.project;
        self.assert_owner_or_author_of_project(agent, &project, GuestsError::SubjectNotThere)
            .await?;

        let mut found = Vec::new();
        for known in self.known_project_guests.reachable_in(&project).await? {
            let joined = self.guests.guests_known_as(&project, &known.who).await?;
            // TODO G12c2b: a known guest outliving their guests is listed too
            if !joined.is_empty() {
                found.push(self.known_guest(&known, &joined).await?);
            }
        }

        Ok(found)
    }

    /// Forgets a known guest, for an owner or an author of their project.
    /// Their guests keep reading where they joined, but they are no longer offered, nor mailed when mentioned.
    /// Someone never known, or who may not see the project, is not there.
    pub async fn forget_known_guest(&self, known: &str, agent: &Agent) -> Result<(), GuestsError> {
        let id = known
            .parse::<KnownProjectGuestId>()
            .map_err(|_| GuestsError::NotKnownToProject)?;
        let Some(standing) = self.known_project_guest(&id).await? else {
            return Err(GuestsError::NotKnownToProject);
        };
        self.assert_owner_or_author_of_project(
            agent,
            standing.project(),
            GuestsError::NotKnownToProject,
        )
        .await?;
        let key = AggregateId::from(&id);

        transacting::retrying!(&*self.transactions, |transaction| {
            match self
                .known_project_guest_events
                .execute(transaction, &key, KnownProjectGuestCommand::Forget, agent)
                .await
            {
                Ok(_) => {}
                Err(ServiceError::NotFound { .. }) => return Ok(()),
                Err(failure) => return Err(GuestsError::from(failure)),
            }
            self.forget_known_whole(transaction, &key).await
        })
    }

    async fn known_project_guest(
        &self,
        id: &KnownProjectGuestId,
    ) -> Result<Option<KnownProjectGuest>, GuestsError> {
        match self
            .known_project_guest_events
            .latest(&AggregateId::from(id))
            .await
        {
            Ok(standing) => Ok(Some(standing.state)),
            Err(ServiceError::NotFound { .. }) => Ok(None),
            Err(failure) => Err(failure.into()),
        }
    }

    /// A known guest as the share dialog shows them, from the guests they joined as, the first joined first.
    async fn known_guest(
        &self,
        known: &KnownProjectGuestSummary,
        joined: &[GuestSummary],
    ) -> Result<KnownGuest, GuestsError> {
        let last = joined
            .last()
            .expect("a known guest is listed only from a guest they joined as");
        let name = match &last.who {
            Joiner::Account(account) => self.names.name_of(account).await?,
            Joiner::Named { name, .. } => Some(name.as_str().to_owned()),
        };
        let mut subjects = Vec::new();
        for summary in joined {
            if !subjects.contains(&summary.subject) {
                subjects.push(summary.subject.clone());
            }
        }

        Ok(KnownGuest {
            id: known.id,
            name,
            with_account: last.who.account().is_some(),
            subjects,
            last_contacted_at: known.last_contacted_at,
            invited_address: joined.iter().find_map(|summary| match &summary.through {
                Through::Address(email) => Some(email.clone()),
                Through::Purpose(_) => None,
            }),
        })
    }
}
