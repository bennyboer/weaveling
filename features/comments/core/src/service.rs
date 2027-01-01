use std::sync::Arc;

use clock::Clock;
use eventsourcing::{Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::catalog::CataloguedComment;
use crate::error::CommentsError;
use crate::id::CommentId;
use crate::piece::{Comment, CommentCommand, CommentEvent, CommentRefused};

/// The comments as their events leave them, each change made within the transaction it is given.
#[derive(Clone)]
pub(crate) struct CommentsService {
    events: Arc<EventSourcingService<Comment>>,
}

impl CommentsService {
    pub(crate) fn new(store: Arc<dyn EventStore<CommentEvent>>, clock: Arc<dyn Clock>) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock)),
        }
    }

    /// Forgets whole the comments that ended before the time given, at most `at_most` of them,
    /// and tells how many it looked at.
    pub(crate) async fn forget_ended_before(
        &self,
        transactions: &dyn Transactions,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ServiceError<CommentRefused>> {
        self.events
            .forget_ended_before(transactions, before, at_most)
            .await
    }

    /// The ids of every piece recorded, after `after`, in the order of their ids' bytes.
    pub(crate) async fn ids_after(
        &self,
        after: Option<&CommentId>,
        at_most: u64,
    ) -> Result<Vec<CommentId>, CommentsError> {
        let after = after.map(AggregateId::from);

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| crate::comments::rebuilding::piece_named(id.as_str()))
            .collect()
    }

    /// A piece as its events now leave it, or none if it was never begun.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    pub(crate) async fn latest_if_any(
        &self,
        within: Option<&mut Transaction>,
        piece: &CommentId,
    ) -> Result<Option<Standing<Comment>>, ServiceError<CommentRefused>> {
        self.events
            .latest_if_any(within, &AggregateId::from(piece))
            .await
    }

    /// A piece as its events leave it within a transaction, as a change answers with it; none once it is deleted.
    pub(crate) async fn as_it_stands(
        &self,
        transaction: &mut Transaction,
        piece: CommentId,
    ) -> Result<Option<CataloguedComment>, CommentsError> {
        let standing = self
            .latest_if_any(Some(transaction), &piece)
            .await?
            .ok_or(CommentsError::CommentNotThere)?;

        Ok(CataloguedComment::of(piece, &standing.state).filter(|_| !standing.state.is_deleted()))
    }

    /// Begins a new piece with the command, answering with it as it then stands.
    pub(crate) async fn begin(
        &self,
        transaction: &mut Transaction,
        piece: CommentId,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<Option<CataloguedComment>, CommentsError> {
        self.events
            .begin(transaction, &AggregateId::from(&piece), command, agent)
            .await?;

        self.as_it_stands(transaction, piece).await
    }

    /// Carries out a command on a piece, answering with it as it then stands.
    pub(crate) async fn carry_out(
        &self,
        transaction: &mut Transaction,
        piece: CommentId,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<Option<CataloguedComment>, CommentsError> {
        self.events
            .execute(transaction, &AggregateId::from(&piece), command, agent)
            .await?;

        self.as_it_stands(transaction, piece).await
    }

    /// Collapses a piece's events into a snapshot of it as it stands, which keeps no submission,
    /// and forgets the messages already sent about it.
    pub(crate) async fn collapse(
        &self,
        transaction: &mut Transaction,
        piece: CommentId,
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        let aggregate = AggregateId::from(&piece);
        self.events.compact(transaction, &aggregate, agent).await?;
        self.events
            .forget_published(transaction, &aggregate)
            .await?;

        Ok(())
    }

    /// Carries out a command that takes words away from a piece, then collapses its events into a snapshot
    /// without them and forgets the messages already sent about it.
    pub(crate) async fn erase(
        &self,
        transaction: &mut Transaction,
        piece: CommentId,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        let aggregate = AggregateId::from(&piece);
        self.events
            .execute(transaction, &aggregate, command, agent)
            .await?;
        self.events.compact(transaction, &aggregate, agent).await?;
        self.events
            .forget_published(transaction, &aggregate)
            .await?;

        Ok(())
    }
}
