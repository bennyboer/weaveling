use std::collections::BTreeSet;

use eventsourcing::{Agent, AggregateId, ServiceError};
use transacting::Transaction;

use crate::error::GuestsError;
use crate::guest::Joiner;
use crate::guests::GuestsCore;
use crate::id::{GuestId, KnownProjectGuestId};
use crate::known_project_guest::{
    Consent, KNOWN_PROJECT_GUEST_KIND, KnownAs, KnownProjectGuestCommand, KnownProjectGuestEvent,
    KnownProjectGuestRefused,
};
use crate::subject::ProjectLink;

impl GuestsCore {
    /// What whoever joined consents to in the project, as the guest it knows them as;
    /// nothing where it knows them not, as a guest who left no address.
    pub async fn consents_of(
        &self,
        project: &ProjectLink,
        joiner: &Joiner,
    ) -> Result<BTreeSet<Consent>, GuestsError> {
        let Some(who) = crate::known_project_guests::known_as(joiner) else {
            return Ok(BTreeSet::new());
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(project, &who));

        match self.known_project_guest_events.latest(&key).await {
            Ok(standing) => Ok(standing.state.consents().clone()),
            Err(ServiceError::NotFound { .. }) => Ok(BTreeSet::new()),
            Err(failure) => Err(failure.into()),
        }
    }

    /// Makes the guest who joined known to the project, within the transaction, with what they consent to,
    /// or adds them and their consents to whom it knows already; a guest who left no address it knows not.
    pub(crate) async fn known_joined(
        &self,
        transaction: &mut Transaction,
        guest: GuestId,
        project: &ProjectLink,
        joiner: &Joiner,
        consents: &BTreeSet<Consent>,
        acting: &Agent,
    ) -> Result<(), GuestsError> {
        let Some(who) = crate::known_project_guests::known_as(joiner) else {
            return Ok(());
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(project, &who));
        let joined = KnownProjectGuestCommand::Join {
            project: project.clone(),
            who,
            guest,
            consents: consents.clone(),
        };

        match self
            .known_project_guest_events
            .execute(transaction, &key, joined.clone(), acting)
            .await
        {
            Ok(_) => Ok(()),
            Err(ServiceError::NotFound { .. }) => {
                self.known_project_guest_events
                    .begin(transaction, &key, joined, acting)
                    .await?;

                Ok(())
            }
            Err(failure) => Err(failure.into()),
        }
    }

    /// Lets the project know the guest no more, within the transaction, as they are forgotten;
    /// whom they joined as is forgotten whole with the last of their guests, events and what was published alike.
    pub(crate) async fn known_left(
        &self,
        transaction: &mut Transaction,
        guest: GuestId,
        project: &ProjectLink,
        joiner: &Joiner,
    ) -> Result<(), GuestsError> {
        let Some(who) = crate::known_project_guests::known_as(joiner) else {
            return Ok(());
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(project, &who));
        let left = match self
            .known_project_guest_events
            .execute(
                transaction,
                &key,
                KnownProjectGuestCommand::Leave(guest),
                &Agent::System,
            )
            .await
        {
            Ok(left) => left,
            Err(ServiceError::NotFound { .. }) => return Ok(()),
            Err(failure) => return Err(failure.into()),
        };
        if left
            .events
            .iter()
            .any(|recorded| recorded.event == KnownProjectGuestEvent::Forgotten)
        {
            self.known_project_guest_store
                .forget(transaction, &key, KNOWN_PROJECT_GUEST_KIND)
                .await
                .map_err(ServiceError::<KnownProjectGuestRefused>::Store)?;
            self.known_project_guest_store
                .forget_published(transaction, &key, KNOWN_PROJECT_GUEST_KIND)
                .await
                .map_err(ServiceError::<KnownProjectGuestRefused>::Store)?;
        }

        Ok(())
    }
}

/// Whom a project knows a guest as: an account as itself, someone without one by the address they left.
fn known_as(joiner: &Joiner) -> Option<KnownAs> {
    match joiner {
        Joiner::Account(account) => Some(KnownAs::Account(account.clone())),
        Joiner::Named { email, .. } => email.clone().map(KnownAs::Address),
    }
}
