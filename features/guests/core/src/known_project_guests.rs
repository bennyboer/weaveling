use std::collections::BTreeSet;

use eventsourcing::{Agent, AggregateId, ServiceError};
use transacting::Transaction;

use crate::catalog::KnownProjectGuestSummary;
use crate::error::GuestsError;
use crate::guest::{Joiner, Joining, Through};
use crate::guests::{GuestsCore, UNCONTACTED_KEPT_FOR};
use crate::id::{GuestId, GuestInvitationId, KnownProjectGuestId};
use crate::invitation::Meant;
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
                Ok(_) => Ok(()),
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
    pub(crate) async fn make_guest_known(
        &self,
        transaction: &mut Transaction,
        guest: GuestId,
        joining: &Joining,
        consents: &BTreeSet<Consent>,
        acting: &Agent,
    ) -> Result<(), GuestsError> {
        let Some(who) = crate::known_project_guests::known_as(&joining.who) else {
            return Ok(());
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(&joining.project, &who));
        let joined = KnownProjectGuestCommand::Join {
            project: joining.project.clone(),
            who,
            guest,
            name: match &joining.who {
                Joiner::Named { name, .. } => Some(name.clone()),
                Joiner::Account(_) => None,
            },
            subject: joining.subject.clone(),
            invited_address: match &joining.through {
                Through::Address(email) => Some(email.clone()),
                Through::Purpose(_) | Through::Account => None,
            },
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

        Ok(())
    }

    /// Lets the project's known guest at the address, or with the account, an invitation is meant for know
    /// they were contacted again, as the invitation was issued or shared again, read back by its id.
    /// An invitation for anyone, or an address or account the project knows not, contacts nobody.
    pub async fn contact_known_guest_through(
        &self,
        within: Option<&mut Transaction>,
        invitation: &GuestInvitationId,
    ) -> Result<(), GuestsError> {
        let issued = match self
            .invitation_events
            .latest(&AggregateId::from(invitation))
            .await
        {
            Ok(standing) => standing.state.issued().clone(),
            Err(ServiceError::NotFound { .. }) => return Ok(()),
            Err(failure) => return Err(failure.into()),
        };
        let who = match issued.meant {
            Meant::ForAddress(email) => KnownAs::Address(email),
            Meant::ForAccount(account) => KnownAs::Account(account),
            Meant::ForAnyone { .. } => return Ok(()),
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(&issued.project, &who));

        transacting::joining!(&*self.transactions, within, |transaction| {
            match self
                .known_project_guest_events
                .execute(
                    transaction,
                    &key,
                    KnownProjectGuestCommand::Contact,
                    &Agent::System,
                )
                .await
            {
                Ok(_) | Err(ServiceError::NotFound { .. }) => Ok(()),
                Err(failure) => Err(GuestsError::from(failure)),
            }
        })
    }

    /// Lets whom the project knows a guest as go by the guest's name, as the guest was renamed,
    /// read back by their id.
    /// A guest forgotten, or one the project knows not, renames nobody.
    pub async fn rename_known_guest_after(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
    ) -> Result<(), GuestsError> {
        let standing = match self.guest_events.latest(&AggregateId::from(guest)).await {
            Ok(standing) => standing.state,
            Err(ServiceError::NotFound { .. }) => return Ok(()),
            Err(failure) => return Err(failure.into()),
        };
        let joined = standing.joined();
        let (Some(name), Some(who)) = (
            joined.who.name(),
            crate::known_project_guests::known_as(&joined.who),
        ) else {
            return Ok(());
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(&joined.project, &who));
        let renaming = KnownProjectGuestCommand::Rename(name.clone());

        transacting::joining!(&*self.transactions, within, |transaction| {
            match self
                .known_project_guest_events
                .execute(transaction, &key, renaming.clone(), &guest.acting())
                .await
            {
                Ok(_) | Err(ServiceError::NotFound { .. }) => Ok(()),
                Err(failure) => Err(GuestsError::from(failure)),
            }
        })
    }

    /// Lets the project know the guest no more, within the transaction, as they are forgotten.
    /// Whom they joined as is forgotten whole with the last of their guests, events and what was published alike,
    /// unless they can still be reached.
    pub(crate) async fn make_guest_unknown(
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

        Ok(())
    }

    /// Forgets whole, events and list alike, no more known guests than asked who have no guest left
    /// and were last contacted long enough ago. It answers how many it forgot.
    /// One contacted, or joined again, since the list was read is kept.
    pub async fn forget_uncontacted_known_guests(&self, at_most: u64) -> Result<u64, GuestsError> {
        let before = self.clock.now() - UNCONTACTED_KEPT_FOR;
        let due = self
            .known_project_guests
            .guestless_contacted_before(before, at_most)
            .await?;
        let mut forgotten = 0;
        for known in &due {
            let key = AggregateId::from(known);
            let let_go = transacting::retrying!(&*self.transactions, |transaction| {
                let decided = match self
                    .known_project_guest_events
                    .execute(
                        transaction,
                        &key,
                        KnownProjectGuestCommand::ForgetIfUncontactedSince(before),
                        &Agent::System,
                    )
                    .await
                {
                    Ok(decided) => decided,
                    Err(ServiceError::NotFound { .. }) => return Ok(false),
                    Err(failure) => return Err(GuestsError::from(failure)),
                };
                if !decided
                    .events
                    .iter()
                    .any(|recorded| recorded.event == KnownProjectGuestEvent::Forgotten)
                {
                    return Ok(false);
                }
                self.forget_known_whole(transaction, &key).await?;

                Ok(true)
            })?;
            if let_go {
                forgotten += 1;
            }
        }

        Ok(forgotten)
    }

    /// Keeps a known guest in the list as they stand, read back by their id;
    /// one forgotten leaves it, a tombstone laid for them.
    pub async fn catalogue_known_project_guest(
        &self,
        within: Option<&mut Transaction>,
        id: &KnownProjectGuestId,
    ) -> Result<(), GuestsError> {
        let standing = match self
            .known_project_guest_events
            .latest(&AggregateId::from(id))
            .await
        {
            Ok(standing) => Some(standing),
            Err(ServiceError::NotFound { .. }) => None,
            Err(failure) => return Err(failure.into()),
        };
        let now = self.clock.now();

        transacting::joining!(&*self.transactions, within, |transaction| {
            match &standing {
                Some(standing) => {
                    self.known_project_guests
                        .remember(
                            transaction,
                            &KnownProjectGuestSummary::of(*id, standing.version, &standing.state),
                        )
                        .await?
                }
                None => {
                    self.known_project_guests
                        .forget(transaction, id, now)
                        .await?
                }
            }

            Ok(())
        })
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
