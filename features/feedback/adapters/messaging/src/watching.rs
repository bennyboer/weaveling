use async_trait::async_trait;
use eventsourcing::AccountId;
use std::str::FromStr;

use feedback_contract::{
    DELETED, FeedbackEventDTO, STOPPED_WATCHING, SUBMITTED, SubjectDTO, WATCHED, WatchesEventDTO,
};
use feedback_core::{FeedbackCore, FeedbackId, ProjectLink};
use inbox::KeptHandler;
use members_contract::{LEFT, MembersEventDTO, REMOVED};
use messaging::{Failure, Handler, Message, WithoutInbox};
use transacting::Transaction;

/// Keeps who watches what in the list as each account's watches leave it, read back from them,
/// apart from the transaction they changed in.
pub struct CatalogueWatchesListener {
    feedback: FeedbackCore,
}

impl CatalogueWatchesListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for CatalogueWatchesListener {
    const NAME: &'static str = "catalogue-watches";
    const LISTENS_TO: &'static [&'static str] = &[WATCHED, STOPPED_WATCHING];
    const WHEN_REFUSED: &'static str =
        "Someone started or stopped watching, but the list of who watches what does not show it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<WatchesEventDTO>(message)?;
        let account = AccountId::from(told.aggregate.id.as_str());
        self.feedback
            .catalogue_watches(Some(transaction), &account)
            .await?;

        Ok(())
    }
}

/// Ends every watch a member held in a project once they left it or were removed, so nothing of a project
/// they no longer read is kept for them.
pub struct StopWatchingOfMembersGoneListener {
    feedback: FeedbackCore,
}

impl StopWatchingOfMembersGoneListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for StopWatchingOfMembersGoneListener {
    const NAME: &'static str = "feedback-stop-watching-of-members-gone";
    const LISTENS_TO: &'static [&'static str] = &[LEFT, REMOVED];
    const WHEN_REFUSED: &'static str =
        "A member left a project or was removed, but still watches its reading copies.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<MembersEventDTO>(message)?;
        let (MembersEventDTO::Left { account } | MembersEventDTO::Removed { account }) =
            told.event.body
        else {
            return Err("this tells of no member gone".into());
        };

        Ok(self
            .feedback
            .stop_watching_in(
                Some(transaction),
                &AccountId::from(account),
                &ProjectLink::from(told.aggregate.id),
            )
            .await?)
    }
}

/// Who gave a piece, as a published message names an account.
const AN_ACCOUNT: &str = "account";

/// Starts whoever gave a piece watching its thread as it is submitted, so they are told of the replies on it:
/// a comment's or a remark's own thread, or the thread a reply was sent in. Anyone but an account watches nothing.
pub struct WatchThreadsWrittenInListener {
    feedback: FeedbackCore,
}

impl WatchThreadsWrittenInListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for WatchThreadsWrittenInListener {
    const NAME: &'static str = "feedback-watch-threads-written-in";
    const LISTENS_TO: &'static [&'static str] = &[SUBMITTED];
    const WHEN_REFUSED: &'static str = "A comment or a reply was given, but whoever gave it does not watch its thread, and is not told of the replies on it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let FeedbackEventDTO::Submitted { submission } = told.event.body else {
            return Err("this tells of no feedback submitted".into());
        };
        let (AN_ACCOUNT, Some(writer), Some(submission)) =
            (told.agent.kind.as_str(), told.agent.id, submission)
        else {
            return Ok(());
        };
        let thread = match SubjectDTO::listed(&submission.subject)
            .ok()
            .and_then(|mut subjects| subjects.pop())
        {
            Some(SubjectDTO::Feedback(root)) => root,
            Some(SubjectDTO::ReadingCopy(_)) => told.aggregate.id,
            None => return Err("a submission tells no subject it was given on".into()),
        };
        let thread = FeedbackId::from_str(&thread)
            .map_err(|_| "a submission names no piece as its thread")?;

        Ok(self
            .feedback
            .watch_thread_written_in(Some(transaction), thread, &AccountId::from(writer))
            .await?)
    }
}

/// Ends every watch on the thread of a piece deleted, so nobody keeps watching a thread that is gone.
/// An erased piece keeps its place and its replies, and its thread its watchers.
pub struct StopWatchingDeletedThreadsListener {
    feedback: FeedbackCore,
}

impl StopWatchingDeletedThreadsListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl Handler for StopWatchingDeletedThreadsListener {
    const NAME: &'static str = "feedback-stop-watching-deleted-threads";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];
    const WHEN_REFUSED: &'static str = "A comment was deleted, but some still watch its thread, though nothing more is told of it.";
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let piece = FeedbackId::from_str(&told.aggregate.id)
            .map_err(|_| "the message names no piece of feedback")?;

        Ok(self.feedback.stop_watching_thread_of(piece).await?)
    }
}
