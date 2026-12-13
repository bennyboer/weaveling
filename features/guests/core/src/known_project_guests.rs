use std::collections::BTreeSet;

use eventsourcing::{Agent, AggregateId, ServiceError};
use transacting::Transaction;

use crate::catalog::KnownProjectGuestSummary;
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

    /// The guest consents to the purpose from now on, or no more, on every copy of the project they joined;
    /// one who left no address, or joined as an account, is not known to the project for it.
    pub async fn consent(
        &self,
        guest: &GuestId,
        project: &ProjectLink,
        joiner: &Joiner,
        consent: Consent,
        given: bool,
    ) -> Result<(), GuestsError> {
        let Joiner::Named {
            email: Some(email), ..
        } = joiner
        else {
            return Err(GuestsError::NotKnownToProject);
        };
        let who = KnownAs::Address(email.clone());
        let key = AggregateId::from(&KnownProjectGuestId::of(project, &who));
        let consenting = if given {
            KnownProjectGuestCommand::Give(consent)
        } else {
            KnownProjectGuestCommand::Withdraw(consent)
        };

        transacting::retrying!(&*self.transactions, |transaction| {
            match self
                .known_project_guest_events
                .execute(transaction, &key, consenting.clone(), &guest.acting())
                .await
            {
                Ok(_) => self.known_catalogued(transaction, &key).await,
                Err(ServiceError::NotFound { .. }) => Err(GuestsError::NotKnownToProject),
                Err(failure) => Err(GuestsError::from(failure)),
            }
        })
    }

    /// Whether whoever joined consents not to the purpose in the project, as the guest it knows them as;
    /// where it knows them not, as a guest who left no address, they consent to nothing.
    pub(crate) async fn does_not_consent_to(
        &self,
        consent: Consent,
        project: &ProjectLink,
        joiner: &Joiner,
    ) -> Result<bool, GuestsError> {
        Ok(!self.consents_of(project, joiner).await?.contains(&consent))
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
            Ok(_) => {}
            Err(ServiceError::NotFound { .. }) => {
                self.known_project_guest_events
                    .begin(transaction, &key, joined, acting)
                    .await?;
            }
            Err(failure) => return Err(failure.into()),
        }

        self.known_catalogued(transaction, &key).await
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
            self.forget_known_whole(transaction, &key).await?;
        }

        self.known_catalogued(transaction, &key).await
    }

    /// Keeps the known guest in the list as they now stand, within the transaction;
    /// one forgotten leaves it.
    pub(crate) async fn known_catalogued(
        &self,
        transaction: &mut Transaction,
        key: &AggregateId,
    ) -> Result<(), GuestsError> {
        let id = key
            .as_str()
            .parse::<KnownProjectGuestId>()
            .expect("a known guest's key is its id");
        match self
            .known_project_guest_events
            .latest_within(transaction, key)
            .await
        {
            Ok(standing) => {
                self.known_project_guests
                    .remember(
                        transaction,
                        &KnownProjectGuestSummary::of(id, &standing.state),
                    )
                    .await?
            }
            Err(ServiceError::NotFound { .. }) => {
                self.known_project_guests.forget(transaction, &id).await?
            }
            Err(failure) => return Err(failure.into()),
        }

        Ok(())
    }

    /// Forgets a known guest's events, within the transaction, and what was published of them,
    /// once they are forgotten.
    pub(crate) async fn forget_known_whole(
        &self,
        transaction: &mut Transaction,
        key: &AggregateId,
    ) -> Result<(), GuestsError> {
        self.known_project_guest_store
            .forget(transaction, key, KNOWN_PROJECT_GUEST_KIND)
            .await
            .map_err(ServiceError::<KnownProjectGuestRefused>::Store)?;
        self.known_project_guest_store
            .forget_published(transaction, key, KNOWN_PROJECT_GUEST_KIND)
            .await
            .map_err(ServiceError::<KnownProjectGuestRefused>::Store)?;

        Ok(())
    }
}

/// Whom a project knows a guest as: an account as itself, someone without one by the address they left.
pub(crate) fn known_as(joiner: &Joiner) -> Option<KnownAs> {
    match joiner {
        Joiner::Account(account) => Some(KnownAs::Account(account.clone())),
        Joiner::Named { email, .. } => email.clone().map(KnownAs::Address),
    }
}
