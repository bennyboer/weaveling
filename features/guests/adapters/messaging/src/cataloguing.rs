use async_trait::async_trait;
use guests_contract::{DELETED, GUEST_JOINED, GuestInvitationEventDTO, ISSUED, WITHDRAWN};
use guests_core::{GuestInvitationId, GuestsCore};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps each invitation in the list of the invitations to its subject, read back as it stands,
/// apart from the transaction it changed in.
pub struct CatalogueGuestInvitationListener {
    guests: GuestsCore,
}

impl CatalogueGuestInvitationListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for CatalogueGuestInvitationListener {
    const NAME: &'static str = "catalogue-guest-invitation";
    const LISTENS_TO: &'static [&'static str] = &[ISSUED, GUEST_JOINED, WITHDRAWN, DELETED];
    const WHEN_REFUSED: &'static str = "An invitation for guests was issued, joined or withdrawn, but the list of a copy's invitations does not show it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestInvitationEventDTO>(message)?;
        let invitation: GuestInvitationId = told
            .aggregate
            .id
            .parse()
            .map_err(|_| "the message names no invitation")?;

        Ok(self
            .guests
            .catalogue(Some(transaction), &invitation)
            .await?)
    }
}
