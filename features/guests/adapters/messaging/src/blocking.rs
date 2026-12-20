use async_trait::async_trait;
use blocks_contract::{
    BLOCKED, BlockEventDTO, BlockedByDTO, BlockedFromDTO, BlockedSubjectDTO, FORGOTTEN, LIFTED,
};
use email::AddressDigest;
use eventsourcing::Version;
use guests_core::{
    Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, GuestsCore, HearsBlocks,
};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps a copy of the addresses that block every mail from the instance, by their digests;
/// settled by each block's newest version, and a block forgotten is not kept again by what is heard of it late.
/// Any other block is left out.
pub struct RememberMailBlocksListener {
    guests: GuestsCore,
}

impl RememberMailBlocksListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for RememberMailBlocksListener {
    const NAME: &'static str = "guests-remember-mail-blocks";
    const LISTENS_TO: &'static [&'static str] = &[BLOCKED, LIFTED, FORGOTTEN];
    const WHEN_REFUSED: &'static str = "A block made, lifted or forgotten did not reach the guests feature. An address that blocks mail from the instance may be mailed a guest's own link on joining, or one that allows it again may not be.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<BlockEventDTO>(message)?;
        let id = BlockLink::from(told.aggregate.id.as_str());
        let version = Version::of(told.aggregate.version);

        match told.event.body {
            BlockEventDTO::Blocked { by, subject, from } => {
                let (
                    BlockedByDTO::Address(digest),
                    BlockedSubjectDTO::Instance,
                    BlockedFromDTO::Mailing,
                ) = (by, subject, from)
                else {
                    return Ok(());
                };
                self.guests
                    .remember_blocked(
                        Some(transaction),
                        &id,
                        &Block {
                            by: BlockedBy::Address(AddressDigest::kept(digest)),
                            subject: BlockedSubject::Instance,
                            from: BlockedFrom::Mailing,
                        },
                        version,
                    )
                    .await?;
            }
            BlockEventDTO::Lifted => {
                self.guests
                    .remember_lifted(Some(transaction), &id, version)
                    .await?;
            }
            BlockEventDTO::Forgotten => {
                self.guests
                    .forget_block(Some(transaction), &id, message.occurred_at)
                    .await?;
            }
        }

        Ok(())
    }
}
