use std::sync::Arc;

use accounts_contract::{AccountEventDTO, DELETED, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use accounts_support::HearsAccountNames;
use clock::Clock;
use eventsourcing::{AccountId, Agent};
use feedback_core::{FeedbackCore, WithTheirComments};
use inbox::KeptHandler;
use messaging::{Failure, Handler, Message, WithoutInbox};
use outbox::{Origin, Outbox};
use serde::{Deserialize, Serialize};
use transactions::Transaction;

pub const DROP_ACCOUNT_DRAFTS: &str = "follow-up.feedback.drop-account-drafts";

/// A deleted account whose drafts are still to be dropped.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct DropAccountDraftsDTO {
    pub account: String,
}

pub const ERASE_ACCOUNT_COMMENTS: &str = "follow-up.feedback.erase-account-comments";

/// A deleted account whose holder asked for their comments to go, still to be erased.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct EraseAccountCommentsDTO {
    pub account: String,
}

/// Hears the names accounts sign up with, so feedback names whoever gave it.
/// Once an account is deleted, it forgets its name, lays its tombstone as a writer and asks for its drafts to be dropped,
/// in one transaction, and, where its holder asked for their comments to go, for those to be erased too.
pub struct RememberAccountNamesListener {
    feedback: FeedbackCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl RememberAccountNamesListener {
    pub fn new(feedback: FeedbackCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            feedback,
            outbox,
            clock,
        }
    }
}

#[async_trait::async_trait]
impl KeptHandler for RememberAccountNamesListener {
    const NAME: &'static str = "feedback-remember-account-names";
    const LISTENS_TO: &'static [&'static str] = &[SIGNED_UP, SIGNED_UP_BY_INVITATION, DELETED];

    /// Keeps the name an account signed up with, or forgets it once the account is deleted.
    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let account = AccountId::from(told.aggregate.id);

        match told.event.body {
            AccountEventDTO::SignedUp { personal }
            | AccountEventDTO::SignedUpByInvitation { personal } => Ok(self
                .feedback
                .remember_account_name(Some(transaction), &account, &personal.name)
                .await?),
            AccountEventDTO::Deleted { delete_comments } => {
                self.feedback
                    .forget_account_name(Some(transaction), &account, message.occurred_at)
                    .await?;
                self.feedback
                    .forget_watches_of(Some(transaction), &account)
                    .await?;
                let with_their_comments = if delete_comments {
                    WithTheirComments::Erase
                } else {
                    WithTheirComments::Keep
                };
                self.feedback
                    .lay_tombstone_of_writer(
                        Some(transaction),
                        &Agent::Account(account.clone()),
                        with_their_comments,
                        message.occurred_at,
                    )
                    .await?;
                let origin = Origin {
                    aggregate: &account.to_string(),
                    kind: "account",
                    version: Some(told.aggregate.version),
                };
                self.outbox
                    .enqueue_follow_up_within(
                        transaction,
                        origin,
                        message,
                        DROP_ACCOUNT_DRAFTS,
                        &DropAccountDraftsDTO {
                            account: account.to_string(),
                        },
                        self.clock.now(),
                    )
                    .await?;
                if delete_comments {
                    self.outbox
                        .enqueue_follow_up_within(
                            transaction,
                            origin,
                            message,
                            ERASE_ACCOUNT_COMMENTS,
                            &EraseAccountCommentsDTO {
                                account: account.to_string(),
                            },
                            self.clock.now(),
                        )
                        .await?;
                }

                Ok(())
            }
            _ => Err("this tells neither a sign-up nor an account deleted".into()),
        }
    }
}

/// Drops the drafts a deleted account left, as nobody can submit them any more; what it submitted stays.
pub struct DropDraftsOfDeletedAccountListener {
    feedback: FeedbackCore,
}

impl DropDraftsOfDeletedAccountListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait::async_trait]
impl Handler for DropDraftsOfDeletedAccountListener {
    const NAME: &'static str = "feedback-drop-drafts-of-deleted-account";
    const LISTENS_TO: &'static [&'static str] = &[DROP_ACCOUNT_DRAFTS];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: DropAccountDraftsDTO = message.payload_as()?;

        Ok(self
            .feedback
            .drop_drafts_of(&AccountId::from(asked.account))
            .await?)
    }
}

/// Erases what a deleted account submitted, comments and replies alike, as its holder asked:
/// each piece keeps its place, so the replies of others on it still read.
pub struct EraseCommentsOfDeletedAccountListener {
    feedback: FeedbackCore,
}

impl EraseCommentsOfDeletedAccountListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait::async_trait]
impl Handler for EraseCommentsOfDeletedAccountListener {
    const NAME: &'static str = "feedback-erase-comments-of-deleted-account";
    const LISTENS_TO: &'static [&'static str] = &[ERASE_ACCOUNT_COMMENTS];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: EraseAccountCommentsDTO = message.payload_as()?;

        Ok(self
            .feedback
            .erase_comments_of(&Agent::Account(AccountId::from(asked.account)))
            .await?)
    }
}
