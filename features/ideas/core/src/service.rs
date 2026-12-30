use std::sync::Arc;

use clock::Clock;
use eventsourcing::{Agent, AggregateId, EventSourcingService, EventStore, Standing, Version};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::error::IdeasError;
use crate::id::IdeaId;
use crate::idea::{Idea, IdeaCommand, IdeaEvent, ProjectLink};
use crate::title::IdeaTitle;

#[derive(Clone)]
pub struct IdeaService {
    events: Arc<EventSourcingService<Idea>>,
    clock: Arc<dyn Clock>,
}

impl IdeaService {
    pub fn new(store: Arc<dyn EventStore<IdeaEvent>>, clock: Arc<dyn Clock>) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            clock,
        }
    }

    /// Forgets whole the ideas that ended before the time given, at most `at_most` of them,
    /// and tells how many it looked at.
    pub async fn forget_ended_before(
        &self,
        transactions: &dyn Transactions,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, IdeasError> {
        Ok(self
            .events
            .forget_ended_before(transactions, before, at_most)
            .await?)
    }

    pub async fn capture(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        title: &str,
        agent: &Agent,
    ) -> Result<IdeaId, IdeasError> {
        let id = IdeaId::generate(self.clock.now());
        let command = IdeaCommand::Capture {
            project: project.clone(),
            title: IdeaTitle::new(title)?,
        };

        self.events
            .begin(transaction, &AggregateId::from(&id), command, agent)
            .await?;

        Ok(id)
    }

    pub async fn latest(
        &self,
        within: Option<&mut Transaction>,
        id: &IdeaId,
    ) -> Result<Standing<Idea>, IdeasError> {
        Ok(self.events.latest(within, &AggregateId::from(id)).await?)
    }

    /// The ids of every idea recorded, after `after`, in the order of their ids' bytes.
    pub async fn ids_after(
        &self,
        after: Option<&IdeaId>,
        at_most: u64,
    ) -> Result<Vec<IdeaId>, IdeasError> {
        let after = after.map(AggregateId::from);

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The idea as it stands, or none if nothing was ever recorded of it.
    pub async fn latest_if_any(
        &self,
        within: Option<&mut Transaction>,
        id: &IdeaId,
    ) -> Result<Option<Standing<Idea>>, IdeasError> {
        Ok(self
            .events
            .latest_if_any(within, &AggregateId::from(id))
            .await?)
    }

    pub async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        title: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        self.carry_out(
            transaction,
            id,
            IdeaCommand::Retitle(IdeaTitle::new(title)?),
            expected,
            agent,
        )
        .await
    }

    pub async fn trash(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        until: OffsetDateTime,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        self.carry_out(
            transaction,
            id,
            IdeaCommand::Trash { until },
            expected,
            agent,
        )
        .await
    }

    pub async fn restore(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        self.carry_out(transaction, id, IdeaCommand::Restore, None, agent)
            .await
    }

    pub async fn purge(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        self.carry_out(transaction, id, IdeaCommand::Purge, None, agent)
            .await
    }

    pub async fn delete(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        self.carry_out(transaction, id, IdeaCommand::Delete, expected, agent)
            .await
    }

    async fn carry_out(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        command: IdeaCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        Ok(self
            .events
            .execute_at(
                transaction,
                &AggregateId::from(id),
                expected,
                command,
                agent,
            )
            .await?
            .version)
    }
}
