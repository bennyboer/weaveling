use eventsourcing::AggregateId;

use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::id::{GuestId, GuestInvitationId, KnownProjectGuestId};

/// What the rebuilds of the guests' three lists ask of the guests: the ids recorded and listed, and each listed again.
impl GuestsCore {
    /// The ids of every invitation recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn invitation_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<GuestInvitationId>, GuestsError> {
        let after: Option<GuestInvitationId> = after.map(str::parse).transpose()?;
        let after = after.as_ref().map(AggregateId::from);

        self.invitation_events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The ids of every invitation listed, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_invitation_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, GuestsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.invitations.ids_after(after, at_most).await?)
    }

    /// How many invitations are listed, for a rebuild to tell how far it is.
    pub async fn catalogued_invitation_count(&self) -> Result<u64, GuestsError> {
        Ok(self.invitations.count().await?)
    }

    /// Lists an invitation again from its stream, for a rebuild.
    /// An invitation whose stream is gone is forgotten.
    pub async fn recatalogue_invitation(&self, invitation: &str) -> Result<(), GuestsError> {
        let id: GuestInvitationId = invitation.parse()?;
        let recorded = self
            .invitation_events
            .latest_if_any(None, &AggregateId::from(&id))
            .await?
            .is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &id).await?;
            } else {
                self.invitations
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok::<_, GuestsError>(())
        })
    }

    /// The ids of every guest recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn guest_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<GuestId>, GuestsError> {
        let after: Option<GuestId> = after.map(str::parse).transpose()?;
        let after = after.as_ref().map(AggregateId::from);

        self.guest_events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The ids of every guest listed, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_guest_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<GuestId>, GuestsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.guests.ids_after(after, at_most).await?)
    }

    /// How many guests are listed, for a rebuild to tell how far it is.
    pub async fn catalogued_guest_count(&self) -> Result<u64, GuestsError> {
        Ok(self.guests.count().await?)
    }

    /// Lists a guest again from their stream, for a rebuild.
    /// A guest whose stream is gone is forgotten.
    pub async fn recatalogue_guest(&self, guest: &str) -> Result<(), GuestsError> {
        let id: GuestId = guest.parse()?;
        let recorded = self
            .guest_events
            .latest_if_any(None, &AggregateId::from(&id))
            .await?
            .is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue_guest(Some(transaction), &id).await?;
            } else {
                self.guests
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok::<_, GuestsError>(())
        })
    }

    /// The ids of every known guest recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn known_project_guest_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<KnownProjectGuestId>, GuestsError> {
        let after: Option<KnownProjectGuestId> = after.map(str::parse).transpose()?;
        let after = after.as_ref().map(AggregateId::from);

        self.known_project_guest_events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The ids of every known guest listed, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_known_project_guest_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<KnownProjectGuestId>, GuestsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.known_project_guests.ids_after(after, at_most).await?)
    }

    /// How many known guests are listed, for a rebuild to tell how far it is.
    pub async fn catalogued_known_project_guest_count(&self) -> Result<u64, GuestsError> {
        Ok(self.known_project_guests.count().await?)
    }

    /// Lists a known guest again from their stream, for a rebuild.
    /// The cataloguing itself forgets a known guest whose stream is gone.
    pub async fn recatalogue_known_project_guest(&self, known: &str) -> Result<(), GuestsError> {
        let id: KnownProjectGuestId = known.parse()?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.catalogue_known_project_guest(Some(transaction), &id)
                .await?;

            Ok::<_, GuestsError>(())
        })
    }
}
