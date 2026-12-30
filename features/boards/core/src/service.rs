use std::sync::Arc;

use clock::Clock;
use eventsourcing::{
    Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing, Version,
};
use registry::Registry;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::board::{Board, BoardCommand, BoardEvent, KIND, ProjectLink};
use crate::error::BoardsError;
use crate::id::BoardId;

#[derive(Clone)]
pub struct BoardService {
    events: Arc<EventSourcingService<Board>>,
    registry: Arc<dyn Registry>,
    clock: Arc<dyn Clock>,
}

pub struct Open {
    pub id: BoardId,
    pub standing: Standing<Board>,
}

impl BoardService {
    pub fn new(
        store: Arc<dyn EventStore<BoardEvent>>,
        registry: Arc<dyn Registry>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            registry,
            clock,
        }
    }

    /// The boards that ended before the time given, at most `at_most` of them.
    pub async fn ended_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<BoardId>, BoardsError> {
        self.events
            .ended_before(before, at_most)
            .await?
            .iter()
            .map(|ended| Ok(ended.as_str().parse()?))
            .collect()
    }

    /// Forgets the board's events if it was discarded before the time given, and tells whether it did.
    /// Its project's key is let go with it, so the registry keeps no claim of a board that is gone.
    pub async fn forget_if_ended_before(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
        before: OffsetDateTime,
    ) -> Result<bool, BoardsError> {
        let aggregate = AggregateId::from(&board);
        let Some(standing) = self
            .events
            .latest_if_any(Some(&mut *transaction), &aggregate)
            .await?
        else {
            return Ok(false);
        };
        if !self
            .events
            .forget_if_ended_before(transaction, &aggregate, before)
            .await?
        {
            return Ok(false);
        }
        self.registry
            .release(
                transaction,
                KIND.as_str(),
                standing.state.project().as_str(),
                &board.to_string(),
            )
            .await?;

        Ok(true)
    }

    pub async fn claim(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        agent: &Agent,
    ) -> Result<BoardId, BoardsError> {
        let mine = BoardId::generate(self.clock.now());
        let held = self
            .registry
            .claim(
                transaction,
                KIND.as_str(),
                project.as_str(),
                &mine.to_string(),
            )
            .await?;
        let id: BoardId = held.parse()?;
        if id == mine {
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&id),
                    BoardCommand::Start {
                        project: project.clone(),
                    },
                    agent,
                )
                .await?;
        }

        Ok(id)
    }

    pub async fn latest(
        &self,
        within: Option<&mut Transaction>,
        board: &BoardId,
    ) -> Result<Standing<Board>, BoardsError> {
        Ok(self
            .events
            .latest(within, &AggregateId::from(board))
            .await?)
    }

    /// The ids of every board recorded, after `after`, in the order of their ids' bytes.
    pub async fn ids_after(
        &self,
        after: Option<&BoardId>,
        at_most: u64,
    ) -> Result<Vec<BoardId>, BoardsError> {
        let after = after.map(AggregateId::from);

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    pub async fn latest_if_any(
        &self,
        board: &BoardId,
    ) -> Result<Option<Standing<Board>>, BoardsError> {
        Ok(self
            .events
            .latest_if_any(None, &AggregateId::from(board))
            .await?)
    }

    /// Carries the command out on the board, or does nothing where there never was one.
    pub async fn carry_out_if_any(
        &self,
        transaction: &mut Transaction,
        board: &BoardId,
        command: BoardCommand,
        agent: &Agent,
    ) -> Result<(), BoardsError> {
        self.events
            .execute_if_any(transaction, &AggregateId::from(board), command, agent)
            .await?;

        Ok(())
    }

    pub async fn carry_out(
        &self,
        transaction: &mut Transaction,
        board: &BoardId,
        command: BoardCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, BoardsError> {
        Ok(self
            .events
            .execute_at(
                transaction,
                &AggregateId::from(board),
                expected,
                command,
                agent,
            )
            .await?
            .version)
    }

    pub async fn board_of(&self, project: &ProjectLink) -> Result<Option<BoardId>, BoardsError> {
        let held = self
            .registry
            .holder(KIND.as_str(), project.as_str())
            .await?;

        Ok(held.map(|held| held.parse()).transpose()?)
    }
}

pub fn not_found(board: &BoardId) -> BoardsError {
    BoardsError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(board),
        kind: KIND,
    })
}
