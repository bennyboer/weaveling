use std::str::FromStr;

use eventsourcing::Agent;
use time::Duration;
use transactions::Transaction;

use crate::about::{About, Subject};
use crate::catalog::{KnownReadingCopy, PendingDraft};
use crate::comment::{Comment, Mentioned};
use crate::error::FeedbackError;
use crate::feedback::{FeedbackCore, ListedFeedback};
use crate::id::FeedbackId;
use crate::link::ReadingCopyLink;
use crate::piece::{FeedbackCommand, Visibility};

/// How long a draft waits on a reading copy not heard of yet before it is dropped.
pub(crate) const PENDING_AT_MOST: Duration = Duration::hours(1);

impl FeedbackCore {
    /// Begins a draft on a reading copy the feedback has not heard of yet, as one just made is heard of a moment later:
    /// it is kept pending, and becomes an ordinary draft once the copy is heard of, where it fits the copy.
    /// Only an account, or anyone where the instance keeps no accounts, makes a copy to draft on; a copy deleted
    /// is not heard of again, so a draft on it is refused.
    /// Once kept, the copy is looked for again: heard of in between, it settled none of the drafts kept after it,
    /// so this one is settled at once. Whichever of the two settles it first, the other passes it by.
    pub(crate) async fn draft_pending(
        &self,
        about: About,
        visibility: Visibility,
        comment: Comment,
        agent: &Agent,
    ) -> Result<ListedFeedback, FeedbackError> {
        self.assert_may_draft_pending(agent)?;
        let copy = crate::feedback::drafted_on(&about)?;
        let draft = PendingDraft {
            id: FeedbackId::generate(self.clock.now()),
            about,
            visibility,
            comment,
            written_by: agent.clone(),
            written_at: self.clock.now(),
        };
        transactions::retrying!(&*self.transactions, |transaction| {
            if self
                .reading_copies
                .kept
                .is_deleted(Some(&mut *transaction), copy.as_str())
                .await?
            {
                return Err(FeedbackError::ReadingCopyUnknown);
            }
            let waiting = self
                .pending_drafts
                .waiting_on(transaction, &copy)
                .await?
                .iter()
                .filter(|waiting| waiting.written_by == *agent)
                .count();
            crate::feedback::DRAFTS_PER_READING_COPY.assert_room_for(1, waiting)?;
            self.pending_drafts.keep(transaction, &draft).await?;

            Ok(())
        })?;
        if let Some(known) = self
            .known_reading_copies(None, std::slice::from_ref(&copy))
            .await?
            .remove(&copy)
        {
            transactions::retrying!(&*self.transactions, |transaction| {
                self.settle_within(transaction, &draft, Some(&known)).await
            })?;
        }
        let mentioned: Vec<Agent> = draft.comment.mentioned().iter().map(Agent::from).collect();
        let names = self
            .names_of(std::iter::once(&draft.written_by).chain(mentioned.iter()))
            .await?;

        Ok(ListedFeedback::of_pending(draft, &names))
    }

    /// Refuses a draft of the agent that still waits on its reading copy, as it cannot be submitted yet.
    /// The copy is heard of a moment later, so it is refused as a copy not heard of yet, to be asked again.
    pub(crate) async fn assert_not_waiting_on_its_reading_copy(
        &self,
        piece: &str,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        let Ok(id) = FeedbackId::from_str(piece) else {
            return Ok(());
        };
        match self.pending_drafts.found(&id).await? {
            Some(draft) if &draft.written_by == agent => Err(FeedbackError::ReadingCopyUnknown),
            _ => Ok(()),
        }
    }

    /// Settles the drafts waiting on a reading copy as it is heard of, in the transaction it is kept in:
    /// each that fits the copy becomes an ordinary draft, any other is dropped.
    pub(crate) async fn settle_drafts_pending_on(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
    ) -> Result<(), FeedbackError> {
        for draft in self.pending_drafts.waiting_on(transaction, copy).await? {
            self.settle_within(transaction, &draft, Some(known)).await?;
        }

        Ok(())
    }

    /// Drops the drafts waiting on a reading copy deleted, in the transaction it is forgotten in.
    pub(crate) async fn drop_drafts_pending_on(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), FeedbackError> {
        for draft in self.pending_drafts.waiting_on(transaction, copy).await? {
            self.pending_drafts.forget(transaction, &draft.id).await?;
        }

        Ok(())
    }

    /// Settles the drafts that waited longer than `PENDING_AT_MOST`, no more than asked, each in a transaction of its own:
    /// one whose copy was heard of meanwhile becomes an ordinary draft where it fits, any other is dropped.
    /// It answers how many it settled.
    pub async fn settle_drafts_pending_too_long(
        &self,
        at_most: usize,
    ) -> Result<u64, FeedbackError> {
        let waited = self
            .pending_drafts
            .begun_before(self.clock.now() - PENDING_AT_MOST, at_most)
            .await?;
        for draft in &waited {
            let known = match draft.reading_copy() {
                Some(copy) => self
                    .known_reading_copies(None, std::slice::from_ref(&copy))
                    .await?
                    .remove(&copy),
                None => None,
            };
            transactions::retrying!(&*self.transactions, |transaction| {
                self.settle_within(transaction, draft, known.as_ref()).await
            })?;
        }

        Ok(u64::try_from(waited.len()).unwrap_or(u64::MAX))
    }

    /// Settles one draft that waited on its copy: forgotten, and begun as an ordinary draft where its copy is known
    /// and it fits it; one settled already is passed by.
    async fn settle_within(
        &self,
        transaction: &mut Transaction,
        draft: &PendingDraft,
        known: Option<&KnownReadingCopy>,
    ) -> Result<(), FeedbackError> {
        if !self.pending_drafts.forget(transaction, &draft.id).await? {
            return Ok(());
        }
        let (Some(copy), Some(known)) = (draft.reading_copy(), known) else {
            return Ok(());
        };
        if !self.fits(draft, &copy, known).await? {
            return Ok(());
        }
        let drafting = FeedbackCommand::Draft {
            project: known.project.clone(),
            about: draft.about.clone(),
            visibility: draft.visibility,
            comment: draft.comment.clone(),
        };
        self.service
            .begin(transaction, draft.id, drafting, &draft.written_by)
            .await?;

        Ok(())
    }

    /// Whether a draft that waited fits the copy heard of, as a draft begun on it now would:
    /// the copy is open, whoever wrote it may give on it, the copy holds no more feedback than it may,
    /// a comment for the readers is an author's, and it mentions only the mentionable.
    async fn fits(
        &self,
        draft: &PendingDraft,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
    ) -> Result<bool, FeedbackError> {
        if !known.is_open_at(self.clock.now()) {
            return Ok(false);
        }
        let writer = &draft.written_by;
        let checked = async {
            self.assert_may_give_on(writer, copy, &known.project)
                .await?;
            let counted = self
                .counted(Subject::ReadingCopy(copy.clone()), writer)
                .await?;
            crate::feedback::COMMENTS_PER_READING_COPY.assert_room_for(1, counted.submitted)?;
            crate::feedback::DRAFTS_PER_READING_COPY.assert_room_for(1, counted.your_drafts)?;
            if draft.visibility == Visibility::Readers {
                self.assert_may_write_for_the_readers_in(writer, &known.project)
                    .await?;
            }
            let mentioned: Vec<Mentioned> = draft.comment.mentioned();
            self.assert_mentioning_only_the_mentionable(
                writer,
                mentioned,
                &known.project,
                &Subject::ReadingCopy(copy.clone()),
            )
            .await
        };

        match checked.await {
            Ok(()) => Ok(true),
            Err(
                FeedbackError::ProjectNotThere
                | FeedbackError::ReadersWrittenForByAuthorsAlone
                | FeedbackError::MentionUnknown
                | FeedbackError::LimitReached(_),
            ) => Ok(false),
            Err(failure) => Err(failure),
        }
    }
}
