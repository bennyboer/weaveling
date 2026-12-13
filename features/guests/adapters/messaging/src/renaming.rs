use async_trait::async_trait;
use guests_contract::{GuestEventDTO, RENAMED};
use guests_core::{GuestId, GuestsCore};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Lets whom a project knows a guest as go by the name the guest was renamed to.
pub struct RenameKnownProjectGuestListener {
    guests: GuestsCore,
}

impl RenameKnownProjectGuestListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for RenameKnownProjectGuestListener {
    const NAME: &'static str = "guests-rename-known-project-guests";
    const LISTENS_TO: &'static [&'static str] = &[RENAMED];
    const WHEN_REFUSED: &'static str = "A guest was renamed, but whom their project knows them as was not. The owners and authors find them under the name before among whom they may invite again.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let guest: GuestId = told
            .aggregate
            .id
            .parse()
            .map_err(|_| "the message names no guest")?;

        Ok(self
            .guests
            .rename_known_guest_after(Some(transaction), &guest)
            .await?)
    }
}
