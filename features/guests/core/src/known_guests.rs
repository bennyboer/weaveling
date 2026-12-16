use email::EmailAddress;
use eventsourcing::{AccountId, Agent, AggregateId, ServiceError};
use time::OffsetDateTime;

use crate::catalog::{GuestInvitationSummary, KnownProjectGuestSummary};
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::id::KnownProjectGuestId;
use crate::invitation::Meant;
use crate::known_project_guest::{KnownAs, KnownProjectGuest, KnownProjectGuestCommand};
use crate::subject::{ProjectLink, Subject};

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
    /// Where they stand in the subject the list was asked around; none if neither invited to it nor joined.
    pub in_subject: Option<InSubject>,
}

/// Where a known guest stands in a subject: invited to it by a link that still lets them in, or joined it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InSubject {
    Invited,
    Joined,
}

impl GuestsCore {
    /// The known guests of the project a subject belongs to, for its owners and authors.
    /// Only those who can be reached are listed: an account, or someone who allowed to be invited again.
    /// Each tells whether they joined the subject, or are invited to it by a link that still lets them in.
    /// Someone who may not see the project is told the subject is not there.
    pub async fn known_guests_around(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<Vec<KnownGuest>, GuestsError> {
        let project = self.known_subject(subject).await?.project;
        self.assert_owner_or_author_of_project(agent, &project, GuestsError::SubjectNotThere)
            .await?;

        let invitations = self.invitations.invitations_on(subject).await?;
        let mut found = Vec::new();
        for known in self.known_project_guests.reachable_in(&project).await? {
            let in_subject = crate::known_guests::standing_in(&known, subject, &invitations);
            found.push(self.known_guest(known, in_subject).await?);
        }

        Ok(found)
    }

    /// The known guests of a project, for its owners and authors, before any copy of it is shared with them,
    /// as when a copy is made and shared at once. Only those who can be reached are listed, as around a subject;
    /// none stands in a subject, as none is asked around. Someone who may not see the project is told it is not there.
    pub async fn known_guests_of_project(
        &self,
        project: &ProjectLink,
        agent: &Agent,
    ) -> Result<Vec<KnownGuest>, GuestsError> {
        self.assert_owner_or_author_of_project(agent, project, GuestsError::SubjectNotThere)
            .await?;

        let mut found = Vec::new();
        for known in self.known_project_guests.reachable_in(project).await? {
            found.push(self.known_guest(known, None).await?);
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

        self.forget_known_project_guest(&id, agent).await
    }

    /// Forgets a known guest whole, events and what was published of them alike, in a transaction of its own.
    /// One forgotten already changes nothing.
    pub(crate) async fn forget_known_project_guest(
        &self,
        known: &KnownProjectGuestId,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let key = AggregateId::from(known);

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

    /// The name a known guest last gave, as an invitation made for them shows it; none once they are forgotten.
    pub async fn name_of_known_guest(
        &self,
        known: &KnownProjectGuestId,
    ) -> Result<Option<String>, GuestsError> {
        Ok(self
            .known_project_guest(known)
            .await?
            .and_then(|standing| standing.name().map(|name| name.as_str().to_owned())))
    }

    /// The name an account signed up with, as an invitation made for it shows it; none once it is deleted.
    pub async fn name_of_account(
        &self,
        account: &AccountId,
    ) -> Result<Option<String>, GuestsError> {
        Ok(self.names.name_of(account).await?)
    }

    pub(crate) async fn known_project_guest(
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

    /// A known guest as the share dialog shows them: an account by the name it signed up with,
    /// anyone else by the name they last gave.
    async fn known_guest(
        &self,
        known: KnownProjectGuestSummary,
        in_subject: Option<InSubject>,
    ) -> Result<KnownGuest, GuestsError> {
        let name = match &known.who {
            KnownAs::Account(account) => self.names.name_of(account).await?,
            KnownAs::Address(_) => known.name.map(|name| name.as_str().to_owned()),
        };

        Ok(KnownGuest {
            id: known.id,
            name,
            with_account: matches!(known.who, KnownAs::Account(_)),
            subjects: known.subjects,
            last_contacted_at: known.last_contacted_at,
            invited_address: known.invited_address,
            in_subject,
        })
    }
}

/// Where a known guest stands in a subject: joined, where a guest of theirs joined it; else invited,
/// where a link on it that still lets someone in was made for them or for the address they are known by.
fn standing_in(
    known: &KnownProjectGuestSummary,
    subject: &Subject,
    invitations: &[GuestInvitationSummary],
) -> Option<InSubject> {
    if known.subjects.contains(subject) {
        return Some(InSubject::Joined);
    }
    let meant_for = |invitation: &GuestInvitationSummary| {
        invitation
            .known
            .as_ref()
            .is_some_and(|invited| invited.known == known.id)
            || matches!(
                (&invitation.meant, &known.who),
                (Meant::ForAddress(email), KnownAs::Address(address)) if email == address
            )
    };

    invitations
        .iter()
        .any(|invitation| invitation.stands() && !invitation.is_full() && meant_for(invitation))
        .then_some(InSubject::Invited)
}
