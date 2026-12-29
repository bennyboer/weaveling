use std::collections::BTreeSet;

use eventsourcing::{Agent, AggregateId, ServiceError};
use limits::Limit;
use transactions::Transaction;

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

/// The guests one project knows.
pub const GUESTS_PER_PROJECT: Limit = Limit::of("guests of one project", 1_000);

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

        Ok(self
            .known_project_guest_events
            .latest_if_any(None, &key)
            .await?
            .map(|standing| standing.state.consents().clone())
            .unwrap_or_default())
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

        transactions::retrying!(&*self.transactions, |transaction| {
            self.known_project_guest_events
                .execute_if_any(transaction, &key, consenting.clone(), &guest.acting())
                .await?
                .ok_or(GuestsError::NotKnownToProject)?;

            Ok(())
        })
    }

    /// Whether whoever joined consents not to the purpose in the project, as the guest it knows them as;
    /// where it knows them not, as a guest who left no address, they consent to nothing.
    pub(crate) async fn does_not_consent_to(
        &self,
        transaction: &mut Transaction,
        consent: Consent,
        project: &ProjectLink,
        joiner: &Joiner,
    ) -> Result<bool, GuestsError> {
        let Some(who) = crate::known_project_guests::known_as(joiner) else {
            return Ok(true);
        };
        let key = AggregateId::from(&KnownProjectGuestId::of(project, &who));

        Ok(!self
            .known_project_guest_events
            .latest_if_any(Some(&mut *transaction), &key)
            .await?
            .is_some_and(|standing| standing.state.consents().contains(&consent)))
    }

    /// Whether the project knows fewer guests than it may, so one more may become known to it.
    /// A guest beyond that still joins; the project only does not remember them to invite again.
    /// The guests counted are listed a moment after each change, so they may lag one or two behind.
    /// Only those who can be reached are listed, so only they are counted. One who cannot be reached
    /// goes with their last guest, so how many of those there are is bound by the guests who joined.
    async fn has_room_for_another_known_guest(
        &self,
        project: &ProjectLink,
    ) -> Result<bool, GuestsError> {
        let known = self.known_project_guests.reachable_in(project).await?.len();

        Ok(GUESTS_PER_PROJECT.assert_room_for(1, known).is_ok())
    }

    /// Makes the guest who joined known to the project, within the transaction, with what they consent to,
    /// or adds them and their consents to whom it knows already; a guest who left no address it knows not.
    /// A project knowing as many guests as it may knows no more.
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

        if self
            .known_project_guest_events
            .execute_if_any(transaction, &key, joined.clone(), acting)
            .await?
            .is_none()
            && self
                .has_room_for_another_known_guest(&joining.project)
                .await?
        {
            self.known_project_guest_events
                .begin(transaction, &key, joined, acting)
                .await?;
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
        transactions::joining!(&*self.transactions, within, |transaction| {
            let Some(standing) = self
                .invitation_events
                .latest_if_any(Some(&mut *transaction), &AggregateId::from(invitation))
                .await?
            else {
                return Ok(());
            };
            let issued = standing.state.issued().clone();
            let who = match issued.meant {
                Meant::ForAddress(email) => KnownAs::Address(email),
                Meant::ForAccount(account) => KnownAs::Account(account),
                Meant::ForAnyone { .. } => return Ok(()),
            };
            let key = AggregateId::from(&KnownProjectGuestId::of(&issued.project, &who));
            self.known_project_guest_events
                .execute_if_any(
                    transaction,
                    &key,
                    KnownProjectGuestCommand::Contact,
                    &Agent::System,
                )
                .await?;

            Ok(())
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
        transactions::joining!(&*self.transactions, within, |transaction| {
            let Some(standing) = self
                .guest_events
                .latest_if_any(Some(&mut *transaction), &AggregateId::from(guest))
                .await?
                .map(|standing| standing.state)
            else {
                return Ok(());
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
            self.known_project_guest_events
                .execute_if_any(transaction, &key, renaming, &guest.acting())
                .await?;

            Ok(())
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
        let known = KnownProjectGuestId::of(project, &who);
        let key = AggregateId::from(&known);
        let Some(left) = self
            .known_project_guest_events
            .execute_if_any(
                transaction,
                &key,
                KnownProjectGuestCommand::Leave(guest),
                &Agent::System,
            )
            .await?
        else {
            return Ok(());
        };
        if left
            .events
            .iter()
            .any(|recorded| recorded.event == KnownProjectGuestEvent::Forgotten)
        {
            self.forget_known_whole(transaction, &known).await?;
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
            let let_go = transactions::retrying!(&*self.transactions, |transaction| {
                let Some(decided) = self
                    .known_project_guest_events
                    .execute_if_any(
                        transaction,
                        &key,
                        KnownProjectGuestCommand::ForgetIfUncontactedSince(before),
                        &Agent::System,
                    )
                    .await?
                else {
                    return Ok(false);
                };
                if !decided
                    .events
                    .iter()
                    .any(|recorded| recorded.event == KnownProjectGuestEvent::Forgotten)
                {
                    return Ok(false);
                }
                self.forget_known_whole(transaction, known).await?;

                Ok::<_, GuestsError>(true)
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
        let now = self.clock.now();

        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .known_project_guest_events
                .latest_if_any(Some(&mut *transaction), &AggregateId::from(id))
                .await?;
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

    /// Forgets a known guest's events, within the transaction, what was published of them,
    /// and their row in the list, where a tombstone is laid, once they are forgotten.
    /// Joining again starts their events over, so the row goes now rather than when the forgetting is heard,
    /// as a row kept from before would stand in for them.
    pub(crate) async fn forget_known_whole(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestId,
    ) -> Result<(), GuestsError> {
        self.known_project_guest_store
            .forget(
                transaction,
                &AggregateId::from(known),
                KNOWN_PROJECT_GUEST_KIND,
            )
            .await
            .map_err(ServiceError::<KnownProjectGuestRefused>::Store)?;
        self.known_project_guests
            .forget(transaction, known, self.clock.now())
            .await?;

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
