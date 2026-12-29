use async_trait::async_trait;
use guests_contract::{GuestInvitationEventDTO, ISSUED, SHARED_AGAIN};
use guests_core::{GuestInvitationId, GuestsCore};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transactions::Transaction;

/// Lets the project's known guest at the address an invitation is meant for know they were contacted again,
/// as it is issued or shared again.
pub struct ContactKnownProjectGuestListener {
    guests: GuestsCore,
}

impl ContactKnownProjectGuestListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for ContactKnownProjectGuestListener {
    const NAME: &'static str = "guests-contact-known-project-guests";
    const LISTENS_TO: &'static [&'static str] = &[ISSUED, SHARED_AGAIN];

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
            .contact_known_guest_through(Some(transaction), &invitation)
            .await?)
    }
}
