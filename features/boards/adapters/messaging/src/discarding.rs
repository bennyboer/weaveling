use std::sync::Arc;

use async_trait::async_trait;
use boards_core::BoardsCore;
use clock::Clock;
use ideas_contract::{DELETED, IdeaEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use serde::{Deserialize, Serialize};
use transactions::Transaction;

pub const LET_GO_EVERYWHERE: &str = "follow-up.board.let-go-everywhere";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LetGoEverywhereDTO {
    pub idea: String,
}

pub struct UnpinOnDeleteListener {
    boards: BoardsCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl UnpinOnDeleteListener {
    pub fn new(boards: BoardsCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            boards,
            outbox,
            clock,
        }
    }
}

#[async_trait]
impl KeptHandler for UnpinOnDeleteListener {
    const NAME: &'static str = "unpin-deleted-idea";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let deleted = eventpublishing::published_in::<IdeaEventDTO>(message)?;
        let idea = deleted.aggregate.id;

        self.boards
            .lay_tombstone(Some(&mut *transaction), &idea, message.occurred_at)
            .await?;
        self.outbox
            .enqueue_follow_up_within(
                transaction,
                Origin::unversioned(&idea, "idea"),
                message,
                LET_GO_EVERYWHERE,
                &LetGoEverywhereDTO { idea: idea.clone() },
                self.clock.now(),
            )
            .await?;

        Ok(())
    }
}

pub struct LetGoOfDeletedIdeaListener {
    boards: BoardsCore,
}

impl LetGoOfDeletedIdeaListener {
    pub fn new(boards: BoardsCore) -> Self {
        Self { boards }
    }
}

#[async_trait]
impl KeptHandler for LetGoOfDeletedIdeaListener {
    const NAME: &'static str = "let-go-of-deleted-idea-everywhere";
    const LISTENS_TO: &'static [&'static str] = &[LET_GO_EVERYWHERE];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let asked: LetGoEverywhereDTO = message.payload_as()?;

        Ok(self
            .boards
            .let_go_everywhere(Some(transaction), &asked.idea)
            .await?)
    }
}

ideas_support::projects_of_ideas_listener!(
    RememberProjectsOfIdeasListener,
    BoardsCore,
    "boards-remember-projects-of-ideas"
);
