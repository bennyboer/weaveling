use std::sync::Arc;

use clock::Clock;
use eventsourcing::{
    Agent, AggregateId, Appended, EventSourcingService, EventStore, ServiceError, Standing, Version,
};
use registry::Registry;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::error::OutlinesError;
use crate::id::{OutlineId, SectionId};
use crate::outline::{KIND, Outline, OutlineCommand, OutlineEvent, ProjectLink};

#[derive(Clone)]
pub struct OutlineService {
    events: Arc<EventSourcingService<Outline>>,
    registry: Arc<dyn Registry>,
    clock: Arc<dyn Clock>,
}

pub struct Open {
    pub id: OutlineId,
    pub standing: Standing<Outline>,
}

pub struct Added {
    pub section: SectionId,
    pub since: Version,
    pub version: Version,
    pub standing: Standing<Outline>,
}

pub struct Changed {
    pub since: Version,
    pub version: Version,
    pub attachments_changed_in: Vec<SectionId>,
    pub standing: Standing<Outline>,
}

pub fn attachments_changed_in(landed: &Appended<OutlineEvent>) -> Vec<SectionId> {
    let mut changed_in = Vec::new();

    for happened in &landed.events {
        let section = match &happened.event {
            OutlineEvent::Attached { to, .. } => to,
            OutlineEvent::Detached { from, .. } => from,
            _ => continue,
        };
        if !changed_in.contains(section) {
            changed_in.push(*section);
        }
    }

    changed_in
}

impl OutlineService {
    pub fn new(
        store: Arc<dyn EventStore<OutlineEvent>>,
        registry: Arc<dyn Registry>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            registry,
            clock,
        }
    }

    /// The outlines discarded before the time given, at most `at_most` of them,
    /// those discarded first coming first.
    pub async fn ended_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<OutlineId>, OutlinesError> {
        self.events
            .ended_before(before, at_most)
            .await?
            .iter()
            .map(|ended| Ok(ended.as_str().parse()?))
            .collect()
    }

    /// Forgets the outline's events if it was discarded before the time given, and tells whether it did.
    /// Its project's key is let go with it, so the registry keeps no claim of an outline that is gone.
    pub async fn forget_if_ended_before(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        before: OffsetDateTime,
    ) -> Result<bool, OutlinesError> {
        let aggregate = AggregateId::from(&outline);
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
                &outline.to_string(),
            )
            .await?;

        Ok(true)
    }

    pub async fn claim(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        agent: &Agent,
    ) -> Result<OutlineId, OutlinesError> {
        let mine = OutlineId::generate(self.clock.now());
        let held = self
            .registry
            .claim(
                transaction,
                KIND.as_str(),
                project.as_str(),
                &mine.to_string(),
            )
            .await?;
        let id: OutlineId = held.parse()?;
        if id == mine {
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&id),
                    OutlineCommand::Start {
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
        outline: &OutlineId,
    ) -> Result<Standing<Outline>, OutlinesError> {
        Ok(self
            .events
            .latest(within, &AggregateId::from(outline))
            .await?)
    }

    /// The ids of every outline recorded, after `after`, in the order of their ids' bytes.
    pub async fn ids_after(
        &self,
        after: Option<&OutlineId>,
        at_most: u64,
    ) -> Result<Vec<OutlineId>, OutlinesError> {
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
        outline: &OutlineId,
    ) -> Result<Option<Standing<Outline>>, OutlinesError> {
        Ok(self
            .events
            .latest_if_any(None, &AggregateId::from(outline))
            .await?)
    }

    /// Carries the command out on the outline, or does nothing where there never was one.
    pub async fn carry_out_if_any(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
        command: OutlineCommand,
        agent: &Agent,
    ) -> Result<(), OutlinesError> {
        self.events
            .execute_if_any(transaction, &AggregateId::from(outline), command, agent)
            .await?;

        Ok(())
    }

    /// Forgets, as the system, the removed sections the outline remembers for long enough by `at`,
    /// then compacts its events into one snapshot and forgets the messages already sent of them,
    /// so that their titles are gone from both. Tells whether there were any to forget.
    pub async fn forget_removed(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
        at: OffsetDateTime,
    ) -> Result<bool, OutlinesError> {
        let aggregate = AggregateId::from(outline);
        let Some(forgotten) = self
            .events
            .execute_if_any(
                transaction,
                &aggregate,
                OutlineCommand::ForgetRemoved { at },
                &Agent::System,
            )
            .await?
        else {
            return Ok(false);
        };
        if forgotten.events.is_empty() {
            return Ok(false);
        }
        self.events
            .compact(transaction, &aggregate, &Agent::System)
            .await?;
        self.events
            .forget_published(transaction, &aggregate)
            .await?;

        Ok(true)
    }

    pub fn new_section(&self) -> SectionId {
        SectionId::generate(self.clock.now())
    }

    pub async fn carry_out(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
        command: OutlineCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Appended<OutlineEvent>, OutlinesError> {
        Ok(self
            .events
            .execute_at(
                transaction,
                &AggregateId::from(outline),
                expected,
                command,
                agent,
            )
            .await?)
    }

    pub async fn outline_of(
        &self,
        project: &ProjectLink,
    ) -> Result<Option<OutlineId>, OutlinesError> {
        let held = self
            .registry
            .holder(KIND.as_str(), project.as_str())
            .await?;

        Ok(held.map(|held| held.parse()).transpose()?)
    }
}

pub fn not_found(outline: &OutlineId) -> OutlinesError {
    OutlinesError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(outline),
        kind: KIND,
    })
}
