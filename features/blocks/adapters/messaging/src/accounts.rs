use std::sync::Arc;

use accounts_contract::{AccountEventDTO, DELETED};
use async_trait::async_trait;
use clock::Clock;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use transacting::Transaction;

use crate::sweeping::{SWEEP_ACCOUNT, SweepAccountDTO};

/// Asks for a deleted account's blocks to be forgotten, by a sweep of their own.
pub struct ForgetDeletedAccountsListener {
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl ForgetDeletedAccountsListener {
    pub fn new(outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self { outbox, clock }
    }
}

#[async_trait]
impl KeptHandler for ForgetDeletedAccountsListener {
    const NAME: &'static str = "blocks-forget-deleted-accounts";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];
    const WHEN_REFUSED: &'static str =
        "An account's deletion did not reach the blocks feature. Its blocks keep its id.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let AccountEventDTO::Deleted = told.event.body else {
            return Err("this tells no account deleted".into());
        };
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
