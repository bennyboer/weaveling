use email::{AddressDigest, UnsubscribeToken};
use eventsourcing::Agent;

use crate::block::{BlockedBy, BlockedFrom, BlockedSubject};
use crate::blocks::BlocksCore;
use crate::error::BlocksError;

impl BlocksCore {
    /// Stops every mail to the address the token was made for that it did not ask for itself,
    /// blocking the instance from mailing it, as the system does for an address.
    /// Unsubscribing again finds the block there.
    /// A token cut short, changed, or made with another key leads nowhere.
    pub async fn unsubscribe(&self, token: &str) -> Result<(), BlocksError> {
        let address = self.unsubscribing(token)?;

        self.block_for_address(
            None,
            &address,
            BlockedSubject::Instance,
            BlockedFrom::Mailing,
        )
        .await
    }

    /// Mails the address the token was made for again, lifting its block of mail from the instance.
    /// An address that gets mail already is left as it is.
    pub async fn resubscribe(&self, token: &str) -> Result<(), BlocksError> {
        let by = BlockedBy::Address(self.unsubscribing(token)?);
        let Some(block) = self.catalog.of(&by).await?.into_iter().find(|block| {
            block.subject == BlockedSubject::Instance && block.from == BlockedFrom::Mailing
        }) else {
            return Ok(());
        };

        self.lifted(&block.id.to_string(), &by, &Agent::System)
            .await
    }

    /// The address an unsubscribe token was made for, by its digest.
    fn unsubscribing(&self, token: &str) -> Result<AddressDigest, BlocksError> {
        UnsubscribeToken::presented(token)
            .digest(&self.address_key)
            .ok_or(BlocksError::LinkNowhere)
    }
}
