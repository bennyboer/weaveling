use eventsourcing::{AccountId, Agent, GuestId, ServiceError};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::about::Subject;
use crate::catalog::WithTheirComments;
use crate::error::FeedbackError;
use crate::feedback::{Asked, FeedbackCore};
use crate::id::FeedbackId;
use crate::link::ReadingCopyLink;
use crate::piece::{Deleter, Feedback, FeedbackCommand, FeedbackRefused};

/// How many pieces of a deleted reading copy are found at once to be swept.
pub(crate) const SWEPT_AT_ONCE: usize = 100;

/// What of a reading copy's feedback is swept: all of it as the copy is deleted, or the drafts left as it closes.
#[derive(Clone, Copy)]
pub(crate) enum Swept {
    Everything,
    Drafts,
}

/// What settling a piece of a writer who is gone does, as they asked: a draft dropped, a submission's words erased,
/// or a guest's submission collapsed, so it keeps no name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settling {
    Drop,
    Erase,
    Collapse,
}

/// How a piece of a writer who is gone is settled as they asked; none once it is deleted or erased,
/// or for an account's submission they asked to keep, which names nobody once its name is forgotten.
pub(crate) fn how_to_settle_piece_of_gone_writer(
    piece: &Feedback,
    with_their_comments: WithTheirComments,
) -> Option<Settling> {
    if piece.is_deleted() || piece.is_erased() {
        return None;
    }
    if piece.is_draft() {
        return Some(Settling::Drop);
    }
    match (with_their_comments, piece.written_by()) {
        (WithTheirComments::Erase, _) => Some(Settling::Erase),
        (WithTheirComments::Keep, Agent::Guest(_)) => Some(Settling::Collapse),
        (WithTheirComments::Keep, _) => None,
    }
}

impl FeedbackCore {
    /// Lays the tombstone of a writer who is gone, with what they asked of what they submitted,
    /// before their pieces are swept, so a piece of theirs heard of only after that is settled as theirs were.
    pub async fn lay_tombstone_of_writer(
        &self,
        within: Option<&mut Transaction>,
        writer: &Agent,
        with_their_comments: WithTheirComments,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.feedback
                .lay_tombstone_of_writer(transaction, writer, with_their_comments, at)
                .await?;

            Ok(())
        })
    }

    /// Settles, as the system, a piece of a writer who is gone that the sweep missed, as they asked.
    /// A piece settled already, or one whose writer is not gone, changes nothing.
    pub async fn settle_left_by_writer_gone(
        &self,
        piece: &FeedbackId,
    ) -> Result<(), FeedbackError> {
        let Some(standing) = self.service.latest_if_any(None, piece).await? else {
            return Ok(());
        };
        let Some(with_their_comments) = self
            .feedback
            .what_gone_writer_asked_for_comments(None, standing.state.written_by())
            .await?
        else {
            return Ok(());
        };
        let settled = match crate::feedback::sweeping::how_to_settle_piece_of_gone_writer(
            &standing.state,
            with_their_comments,
        ) {
            Some(Settling::Drop) => self.drop_draft(*piece).await,
            Some(Settling::Erase) => self.erase_words_of(*piece).await,
            Some(Settling::Collapse) => {
                transactions::retrying!(&*self.transactions, |transaction| {
                    self.service
                        .collapse(transaction, *piece, &Agent::System)
                        .await
                })
            }
            None => Ok(()),
        };

        match settled {
            Ok(()) | Err(FeedbackError::FeedbackNotThere) => Ok(()),
            Err(failure) => Err(failure),
        }
    }

    /// Deletes every piece given or drafted in a deleted reading copy, as the system, a batch at a time,
    /// each erased in a transaction of its own; once none is left, it is done. Asked again, it carries on where it was.
    pub async fn sweep_reading_copy(&self, copy: &ReadingCopyLink) -> Result<(), FeedbackError> {
        let subject = Subject::ReadingCopy(copy.clone());
        self.erase_in_batches(&subject, Swept::Everything).await?;

        self.stop_watches_on(&subject).await
    }

    /// Drops the drafts left unsubmitted in reading copies closed by now, as the system, no more copies than asked;
    /// each copy is kept as done once its drafts are gone. It answers how many copies it did.
    pub async fn drop_drafts_of_closed_copies(&self, at_most: usize) -> Result<u64, FeedbackError> {
        let closed = self
            .drafts_dropped
            .closed_with_drafts_left(self.clock.now(), at_most)
            .await?;
        for copy in &closed {
            self.erase_in_batches(&Subject::ReadingCopy(copy.copy.clone()), Swept::Drafts)
                .await?;
            transactions::retrying!(&*self.transactions, |transaction| {
                self.drafts_dropped
                    .mark_drafts_dropped(transaction, copy)
                    .await?;

                Ok::<_, FeedbackError>(())
            })?;
        }

        Ok(u64::try_from(closed.len()).unwrap_or(u64::MAX))
    }

    /// Drops every draft a deleted account left, in every copy, as the system, each erased in a transaction of its own.
    /// What it submitted stays, as the authors' to keep, naming nobody. Asked again, it carries on where it was.
    pub async fn drop_drafts_of(&self, account: &AccountId) -> Result<(), FeedbackError> {
        self.drop_drafts(&Agent::Account(account.clone()), &Asked::default())
            .await
    }

    /// Drops the drafts a guest left on a reading copy once their shut-out settled, as the system, each erased in a
    /// transaction of its own, as the guests tell it; with or without an account, it is the guest's drafts there alone.
    /// What they submitted stays, named and marked as a guest's. Asked again, it carries on where it was.
    pub async fn drop_drafts_of_guest(
        &self,
        guest: &Agent,
        copy: &ReadingCopyLink,
    ) -> Result<(), FeedbackError> {
        let on_the_copy = Asked {
            subjects: Some(vec![Subject::ReadingCopy(copy.clone())]),
            ..Asked::default()
        };

        self.drop_drafts(guest, &on_the_copy).await
    }

    /// Erases everything a writer submitted, comments and replies in every project, as they leave asking for their
    /// comments to go, as the system, each piece in a transaction of its own. Each keeps its place, so the replies
    /// of others on it still read. Their drafts are dropped apart. Asked again, it carries on where it was.
    pub async fn erase_comments_of(&self, writer: &Agent) -> Result<(), FeedbackError> {
        let mut after: Option<FeedbackId> = None;
        loop {
            let batch = self
                .feedback
                .given_by(writer, after.as_ref(), SWEPT_AT_ONCE)
                .await?;
            let Some(last) = batch.last().copied() else {
                return Ok(());
            };
            for piece in batch {
                match self.erase_words_of(piece).await {
                    Ok(()) | Err(FeedbackError::FeedbackNotThere) => {}
                    Err(failure) => return Err(failure),
                }
            }
            after = Some(last);
        }
    }

    /// Collapses into snapshots what a guest without an account submitted, comments and replies in every project,
    /// as they are forgotten keeping their comments, as the system, each piece in a transaction of its own:
    /// a snapshot keeps no submission, so none keeps the name they went by. Each piece keeps its words and its place.
    /// Asked again, it carries on where it was.
    pub async fn forget_name_in_submissions_of(
        &self,
        guest: &GuestId,
    ) -> Result<(), FeedbackError> {
        let writer = Agent::Guest(guest.clone());
        let mut after: Option<FeedbackId> = None;
        loop {
            let batch = self
                .feedback
                .given_by(&writer, after.as_ref(), SWEPT_AT_ONCE)
                .await?;
            let Some(last) = batch.last().copied() else {
                return Ok(());
            };
            for piece in batch {
                transactions::retrying!(&*self.transactions, |transaction| {
                    self.service
                        .collapse(transaction, piece, &Agent::System)
                        .await
                })?;
            }
            after = Some(last);
        }
    }

    /// Takes a piece's words and its writer away and collapses its events into a snapshot without them,
    /// forgetting the messages already sent about it, all in one transaction.
    async fn erase_words_of(&self, piece: FeedbackId) -> Result<(), FeedbackError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .erase(transaction, piece, FeedbackCommand::Erase, &Agent::System)
                .await
        })
    }

    /// Erases a writer's drafts where asked, as the system, each in a transaction of its own.
    async fn drop_drafts(&self, writer: &Agent, asked: &Asked) -> Result<(), FeedbackError> {
        let drafts = self.feedback.drafts_of(asked, writer).await?;
        for draft in drafts {
            self.drop_draft(draft.id).await?;
        }

        Ok(())
    }

    /// Deletes a draft and erases its words, as the system, in one transaction.
    /// The catalog may still list a piece as a draft that was submitted meanwhile.
    /// The piece itself refuses then, and it is passed by, so a submission stays.
    /// A draft has no replies, so none are erased first.
    async fn drop_draft(&self, piece: FeedbackId) -> Result<(), FeedbackError> {
        let dropped = transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .erase(
                    transaction,
                    piece,
                    FeedbackCommand::Delete(Deleter::DraftSweep),
                    &Agent::System,
                )
                .await
        });

        match dropped {
            Ok(())
            | Err(
                FeedbackError::FeedbackNotThere
                | FeedbackError::Events(ServiceError::Refused(FeedbackRefused::NoLongerADraft)),
            ) => Ok(()),
            Err(failure) => Err(failure),
        }
    }

    /// Erases a subject's pieces as the system, a batch at a time, walking them once in the order of their ids,
    /// so it ends however soon the catalog shows them erased.
    pub(crate) async fn erase_in_batches(
        &self,
        subject: &Subject,
        swept: Swept,
    ) -> Result<(), FeedbackError> {
        let mut after: Option<FeedbackId> = None;
        loop {
            let batch = match swept {
                Swept::Everything => {
                    self.feedback
                        .pieces_on(subject, after.as_ref(), SWEPT_AT_ONCE)
                        .await?
                }
                Swept::Drafts => {
                    self.feedback
                        .drafts_on(subject, after.as_ref(), SWEPT_AT_ONCE)
                        .await?
                }
            };
            let Some(last) = batch.last().copied() else {
                return Ok(());
            };
            for piece in batch {
                match swept {
                    Swept::Everything => {
                        match self.erase(piece, Deleter::System, &Agent::System).await {
                            Ok(()) | Err(FeedbackError::FeedbackNotThere) => {}
                            Err(failure) => return Err(failure),
                        }
                    }
                    Swept::Drafts => self.drop_draft(piece).await?,
                }
            }
            after = Some(last);
        }
    }

    /// Deletes a piece and erases its words: its events collapse into a snapshot that holds neither what it was about
    /// nor what it said, and the messages already sent about it are forgotten, all in one transaction.
    /// What is given on it, its replies, goes first, by the system, so a piece left behind by a failure still leads to them.
    pub(crate) async fn erase(
        &self,
        piece: FeedbackId,
        deleter: Deleter,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        Box::pin(self.erase_in_batches(&Subject::Feedback(piece), Swept::Everything)).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .erase(transaction, piece, FeedbackCommand::Delete(deleter), agent)
                .await
        })
    }
}
