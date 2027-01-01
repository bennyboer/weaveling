use std::sync::Arc;

use clock::Clock;
use comments_core::{CommentsCore, KnownReadingCopy, ProjectLink, ReadingCopyLink};
use eventsourcing::AccountId;
use inbox::KeptHandler;
use messaging::{Failure, Handler, Message, WithoutInbox};
use outbox::{Origin, Outbox};
use projects_contract::context::PROJECT;
use readings_contract::{DELETED, EXTENDED, MADE, ReadingCopyEventDTO};
use serde::{Deserialize, Serialize};
use transactions::Transaction;

pub const SWEEP_READING_COPY: &str = "follow-up.comments.sweep-reading-copy";

/// A deleted reading copy whose comments are still to be swept.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SweepReadingCopyDTO {
    pub reading_copy: String,
}

/// Hears each reading copy made, extended and deleted, so comments knows the project a copy was made of and until when it is open.
/// Once a copy is deleted, it asks for its comments to be swept, in the transaction that forgets the copy.
pub struct RememberReadingCopiesListener {
    comments: CommentsCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl RememberReadingCopiesListener {
    pub fn new(comments: CommentsCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            comments,
            outbox,
            clock,
        }
    }
}

#[async_trait::async_trait]
impl KeptHandler for RememberReadingCopiesListener {
    const NAME: &'static str = "comments-remember-reading-copies";
    const LISTENS_TO: &'static [&'static str] = &[MADE, EXTENDED, DELETED];

    /// Keeps the copy as the newest message tells it, or forgets it once it is deleted.
    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ReadingCopyEventDTO>(message)?;
        let copy = ReadingCopyLink::from(told.aggregate.id);
        let open_until = match told.event.body {
            ReadingCopyEventDTO::Made { open_until, .. }
            | ReadingCopyEventDTO::Extended { open_until, .. } => open_until,
            ReadingCopyEventDTO::Deleted => {
                self.comments
                    .forget_reading_copy(Some(transaction), &copy, message.occurred_at)
                    .await?;
                self.outbox
                    .enqueue_follow_up_within(
                        transaction,
                        Origin {
                            aggregate: copy.as_str(),
                            kind: "reading-copy",
                            version: Some(told.aggregate.version),
                        },
                        message,
                        SWEEP_READING_COPY,
                        &SweepReadingCopyDTO {
                            reading_copy: copy.to_string(),
                        },
                        self.clock.now(),
                    )
                    .await?;

                return Ok(());
            }
            ReadingCopyEventDTO::Renamed { .. } => {
                return Err("a copy renamed tells comments nothing".into());
            }
        };
        let project = told
            .context
            .get(PROJECT)
            .ok_or("a reading copy's message tells no project")?;
        let open_until = match open_until {
            Some(until) => {
                Some(clock::text::read(&until).ok_or("a reading copy is open until no time")?)
            }
            None => None,
        };

        Ok(self
            .comments
            .remember_reading_copy(
                Some(transaction),
                &copy,
                &KnownReadingCopy {
                    project: ProjectLink::from(project.as_str()),
                    open_until,
                },
                told.aggregate.version,
            )
            .await?)
    }
}

/// Who acted, as a published message names an account.
const AN_ACCOUNT: &str = "account";

/// Starts whoever made a reading copy watching it, so they are told of the comments given on it.
/// A copy made by no account is watched by nobody.
pub struct WatchReadingCopiesMadeListener {
    comments: CommentsCore,
}

impl WatchReadingCopiesMadeListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait::async_trait]
impl KeptHandler for WatchReadingCopiesMadeListener {
    const NAME: &'static str = "comments-watch-reading-copies-made";
    const LISTENS_TO: &'static [&'static str] = &[MADE];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ReadingCopyEventDTO>(message)?;
        let (AN_ACCOUNT, Some(maker)) = (told.agent.kind.as_str(), told.agent.id) else {
            return Ok(());
        };

        Ok(self
            .comments
            .watch_reading_copy_made(
                Some(transaction),
                &ReadingCopyLink::from(told.aggregate.id),
                &AccountId::from(maker),
            )
            .await?)
    }
}

/// Deletes the comments of a deleted reading copy, drafts and all, erasing every word of it,
/// and ends every watch on it.
pub struct SweepCommentsOfDeletedReadingCopyListener {
    comments: CommentsCore,
}

impl SweepCommentsOfDeletedReadingCopyListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait::async_trait]
impl Handler for SweepCommentsOfDeletedReadingCopyListener {
    const NAME: &'static str = "comments-sweep-deleted-reading-copy";
    const LISTENS_TO: &'static [&'static str] = &[SWEEP_READING_COPY];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: SweepReadingCopyDTO = message.payload_as()?;

        Ok(self
            .comments
            .sweep_reading_copy(&ReadingCopyLink::from(asked.reading_copy))
            .await?)
    }
}
