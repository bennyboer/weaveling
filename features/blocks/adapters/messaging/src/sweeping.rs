use async_trait::async_trait;
use blocks_core::{BlockedBy, BlockedSubject, BlocksCore, ProjectLink};
use eventsourcing::AccountId;
use messaging::{Failure, Handler, Message, WithoutInbox};
use serde::{Deserialize, Serialize};

pub const SWEEP_PROJECT: &str = "follow-up.block.sweep-project";
pub const SWEEP_ACCOUNT: &str = "follow-up.block.sweep-account";

/// Asks for every block keeping out a deleted project to be forgotten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepProjectDTO {
    pub project: String,
}

/// Asks for every block of a deleted account to be forgotten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepAccountDTO {
    pub account: String,
}

/// Forgets the blocks of what is gone: those keeping out a deleted project, and those of a deleted account.
/// It reads them page by page, and a block forgotten already counts as done, so it needs no inbox.
pub struct ForgetBlocksOfTheGoneListener {
    blocks: BlocksCore,
}

impl ForgetBlocksOfTheGoneListener {
    pub fn new(blocks: BlocksCore) -> Self {
        Self { blocks }
    }
}

#[async_trait]
impl Handler for ForgetBlocksOfTheGoneListener {
    const NAME: &'static str = "forget-blocks-of-the-gone";
    const LISTENS_TO: &'static [&'static str] = &[SWEEP_PROJECT, SWEEP_ACCOUNT];
    const WHEN_REFUSED: &'static str = "The blocks of a deleted project or a deleted account were not forgotten. They stay listed, and keep the account's id.";
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        match message.routing.to_string().as_str() {
            SWEEP_PROJECT => {
                let asked: SweepProjectDTO = message.payload_as()?;
                Ok(self
                    .blocks
                    .sweep_subject(&BlockedSubject::Project(ProjectLink::from(asked.project)))
                    .await?)
            }
            SWEEP_ACCOUNT => {
                let asked: SweepAccountDTO = message.payload_as()?;
                Ok(self
                    .blocks
                    .sweep_blocker(&BlockedBy::Account(AccountId::from(asked.account)))
                    .await?)
            }
            _ => Err("this asks for no sweep of blocks".into()),
        }
    }
}
