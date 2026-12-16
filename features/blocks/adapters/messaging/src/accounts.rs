use std::sync::Arc;

use accounts_contract::{AccountEventDTO, DELETED};
use async_trait::async_trait;
use blocks_core::BlocksCore;
use clock::Clock;
use eventsourcing::AccountId;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use transacting::Transaction;

use crate::sweeping::{SWEEP_ACCOUNT, SweepAccountDTO};

/// Forgets a deleted account's address at once, and asks for its blocks to be forgotten, by a sweep of their own.
pub struct ForgetDeletedAccountsListener {
    blocks: BlocksCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl ForgetDeletedAccountsListener {
    pub fn new(blocks: BlocksCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            blocks,
            outbox,
            clock,
        }
    }
}

#[async_trait]
impl KeptHandler for ForgetDeletedAccountsListener {
    const NAME: &'static str = "blocks-forget-deleted-accounts";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];
    const WHEN_REFUSED: &'static str = "An account's deletion did not reach the blocks feature. Its blocks keep its id, and its address's digest stays known.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let AccountEventDTO::Deleted { .. } = told.event.body else {
            return Err("this tells no account deleted".into());
        };
        self.blocks
            .forget_account_address(
                Some(&mut *transaction),
                &AccountId::from(told.aggregate.id.as_str()),
                message.occurred_at,
            )
            .await?;
        self.outbox
            .enqueue_follow_up_within(
                transaction,
                Origin::unversioned(&told.aggregate.id, "account"),
                message,
                SWEEP_ACCOUNT,
                &SweepAccountDTO {
                    account: told.aggregate.id.clone(),
                },
                self.clock.now(),
            )
            .await?;

        Ok(())
    }
}
