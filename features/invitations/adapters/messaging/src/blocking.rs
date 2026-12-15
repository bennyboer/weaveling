use async_trait::async_trait;
use blocks_contract::{
    BLOCKED, BlockEventDTO, BlockedByDTO, BlockedFromDTO, BlockedSubjectDTO, FORGOTTEN, LIFTED,
};
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use invitations_core::{
    Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, InvitationsCore, ProjectLink,
};
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps a copy of the blocks accounts made, so that an invitation into a project an account blocks
/// is not listed for it; settled by each block's newest version,
/// and a block forgotten is not kept again by what is heard of it late.
/// A block by an address is left out, as invitations lists invitations to accounts alone.
pub struct RememberBlocksListener {
    invitations: InvitationsCore,
}

impl RememberBlocksListener {
    pub fn new(invitations: InvitationsCore) -> Self {
        Self { invitations }
    }
}

#[async_trait]
impl KeptHandler for RememberBlocksListener {
    const NAME: &'static str = "invitations-remember-blocks";
    const LISTENS_TO: &'static [&'static str] = &[BLOCKED, LIFTED, FORGOTTEN];
    const WHEN_REFUSED: &'static str = "A block made, lifted or forgotten did not reach the invitations feature. An account may see an invitation from a project it blocked, or not see one from a project it let in again.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<BlockEventDTO>(message)?;
        let id = BlockLink::from(told.aggregate.id.as_str());
        let version = Version::of(told.aggregate.version);

        match told.event.body {
            BlockEventDTO::Blocked {
                by: BlockedByDTO::Address(_),
                ..
            } => {}
            BlockEventDTO::Blocked {
                by: BlockedByDTO::Account(account),
                subject,
                from,
            } => {
                self.invitations
                    .remember_blocked(
                        Some(transaction),
                        &id,
                        &Block {
                            by: BlockedBy::Account(AccountId::from(account)),
                            subject: crate::blocking::subject(subject),
                            from: crate::blocking::from(from),
                        },
                        version,
                    )
                    .await?;
            }
            BlockEventDTO::Lifted => {
                self.invitations
                    .remember_lifted(Some(transaction), &id, version)
                    .await?;
            }
            BlockEventDTO::Forgotten => {
                self.invitations
                    .forget_block(Some(transaction), &id, message.occurred_at)
                    .await?;
            }
        }

        Ok(())
    }
}

fn subject(subject: BlockedSubjectDTO) -> BlockedSubject {
    match subject {
        BlockedSubjectDTO::Project(project) => {
            BlockedSubject::Project(ProjectLink::from(project.as_str()))
        }
    }
}

fn from(from: BlockedFromDTO) -> BlockedFrom {
    match from {
        BlockedFromDTO::Inviting => BlockedFrom::Inviting,
    }
}
