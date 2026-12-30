use std::sync::Arc;

use clock::Clock;
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing,
    StoreError, Version,
};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::error::MembersCoreError;
use crate::members::{Members, MembersCommand, MembersEvent, ProjectLink};

#[derive(Clone)]
pub struct MembersService {
    events: Arc<EventSourcingService<Members>>,
}

impl MembersService {
    pub fn new(store: Arc<dyn EventStore<MembersEvent>>, clock: Arc<dyn Clock>) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock)),
        }
    }

    /// The projects whose members were disbanded before the time given, at most `at_most` of them,
    /// those disbanded first coming first.
    pub async fn ended_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<ProjectLink>, MembersCoreError> {
        Ok(self
            .events
            .ended_before(before, at_most)
            .await?
            .iter()
            .map(|ended| ProjectLink::from(ended.as_str()))
            .collect())
    }

    /// Forgets the events of a project's members if they were disbanded before the time given,
    /// and tells whether it did.
    pub async fn forget_if_ended_before(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        before: OffsetDateTime,
    ) -> Result<bool, MembersCoreError> {
        Ok(self
            .events
            .forget_if_ended_before(transaction, &AggregateId::from(project), before)
            .await?)
    }

    /// Collapses a project's members into one snapshot, as the system, and forgets the messages
    /// they already sent. So nothing in their events still names someone let go.
    pub async fn compact(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), MembersCoreError> {
        let aggregate = AggregateId::from(project);
        self.events
            .compact(transaction, &aggregate, &Agent::System)
            .await?;
        self.events
            .forget_published(transaction, &aggregate)
            .await?;

        Ok(())
    }

    pub async fn found(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        owner: AccountId,
        agent: &Agent,
    ) -> Result<(), MembersCoreError> {
        match self
            .events
            .begin(
                transaction,
                &AggregateId::from(project),
                MembersCommand::Found { owner },
                agent,
            )
            .await
        {
            Ok(_) | Err(ServiceError::Store(StoreError::Outdated { .. })) => Ok(()),
            Err(refused) => Err(refused.into()),
        }
    }

    pub async fn carry_out(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        command: MembersCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, MembersCoreError> {
        Ok(self
            .events
            .execute_at(
                transaction,
                &AggregateId::from(project),
                expected,
                command,
                agent,
            )
            .await?
            .version)
    }

    pub async fn disband(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        agent: &Agent,
    ) -> Result<(), MembersCoreError> {
        let id = AggregateId::from(project);

        if self
            .events
            .execute_if_any(&mut *transaction, &id, MembersCommand::Disband, agent)
            .await?
            .is_none()
        {
            self.events
                .begin(transaction, &id, MembersCommand::Disband, agent)
                .await?;
        }

        Ok(())
    }

    pub async fn latest(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<Standing<Members>, MembersCoreError> {
        Ok(self
            .events
            .latest(within, &AggregateId::from(project))
            .await?)
    }

    pub async fn latest_if_any(
        &self,
        project: &ProjectLink,
    ) -> Result<Option<Standing<Members>>, MembersCoreError> {
        Ok(self
            .events
            .latest_if_any(None, &AggregateId::from(project))
            .await?)
    }

    /// The projects whose members were recorded, after `after`, in the order of their ids' bytes.
    pub async fn projects_after(
        &self,
        after: Option<&ProjectLink>,
        at_most: u64,
    ) -> Result<Vec<ProjectLink>, MembersCoreError> {
        let after = after.map(AggregateId::from);

        Ok(self
            .events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| ProjectLink::from(id.as_str()))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use clock::FixedClock;
    use eventsourcing::{AggregateType, InMemoryEventStore, Recorded, Version};
    use time::OffsetDateTime;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;

    fn ada() -> AccountId {
        AccountId::from("account_ada")
    }

    #[tokio::test]
    async fn the_members_of_a_project_are_founded_once_however_often_it_is_asked() {
        // given: a project without members
        let store: Arc<InMemoryEventStore<MembersEvent>> = Arc::new(InMemoryEventStore::new());
        let members = MembersService::new(
            store.clone(),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        );
        let project = ProjectLink::from("project_1");

        let transactions = InMemoryTransactions::new();

        // when: its members are founded twice, each time by another owner
        for owner in [ada(), AccountId::from("account_grace")] {
            let mut transaction = transactions
                .begin()
                .await
                .expect("beginning should succeed");
            members
                .found(&mut transaction, &project, owner, &Agent::System)
                .await
                .expect("founding again is no failure");
            transaction
                .finish()
                .await
                .expect("finishing should succeed");
        }

        // then: they were founded once, by the first
        let founded = store
            .read_from(
                None,
                &AggregateId::from(&project),
                crate::KIND,
                Version::of(1),
            )
            .await
            .expect("reading should succeed");
        assert_eq!(
            founded
                .into_iter()
                .map(|recorded| recorded.event)
                .collect::<Vec<_>>(),
            vec![MembersEvent::Founded { owner: ada() }]
        );
    }

    struct DownStore;

    fn down(aggregate: &AggregateId, kind: AggregateType) -> StoreError {
        StoreError::Backend {
            aggregate: aggregate.clone(),
            kind,
            detail: "the store is down".to_owned(),
        }
    }

    #[async_trait]
    impl EventStore<MembersEvent> for DownStore {
        async fn append(
            &self,
            _transaction: &mut Transaction,
            aggregate: &AggregateId,
            kind: AggregateType,
            _expected: Version,
            _events: &[Recorded<MembersEvent>],
        ) -> Result<(), StoreError> {
            Err(down(aggregate, kind))
        }

        async fn read_from(
            &self,
            _within: Option<&mut Transaction>,
            aggregate: &AggregateId,
            kind: AggregateType,
            _from: Version,
        ) -> Result<Vec<Recorded<MembersEvent>>, StoreError> {
            Err(down(aggregate, kind))
        }

        async fn read_through(
            &self,
            aggregate: &AggregateId,
            kind: AggregateType,
            _from: Version,
            _through: Version,
        ) -> Result<Vec<Recorded<MembersEvent>>, StoreError> {
            Err(down(aggregate, kind))
        }

        async fn latest_snapshot(
            &self,
            _within: Option<&mut Transaction>,
            aggregate: &AggregateId,
            kind: AggregateType,
        ) -> Result<Option<Recorded<MembersEvent>>, StoreError> {
            Err(down(aggregate, kind))
        }

        async fn snapshot_at_or_before(
            &self,
            aggregate: &AggregateId,
            kind: AggregateType,
            _version: Version,
        ) -> Result<Option<Recorded<MembersEvent>>, StoreError> {
            Err(down(aggregate, kind))
        }

        async fn prune_through(
            &self,
            _transaction: &mut Transaction,
            aggregate: &AggregateId,
            kind: AggregateType,
            _through: Version,
        ) -> Result<(), StoreError> {
            Err(down(aggregate, kind))
        }

        async fn forget(
            &self,
            _transaction: &mut Transaction,
            aggregate: &AggregateId,
            kind: AggregateType,
        ) -> Result<(), StoreError> {
            Err(down(aggregate, kind))
        }

        async fn forget_published(
            &self,
            _transaction: &mut Transaction,
            aggregate: &AggregateId,
            kind: AggregateType,
        ) -> Result<(), StoreError> {
            Err(down(aggregate, kind))
        }

        async fn mark_ended(
            &self,
            _transaction: &mut Transaction,
            aggregate: &AggregateId,
            kind: AggregateType,
            _at: OffsetDateTime,
        ) -> Result<(), StoreError> {
            Err(down(aggregate, kind))
        }

        async fn mark_going_on(
            &self,
            _transaction: &mut Transaction,
            aggregate: &AggregateId,
            kind: AggregateType,
        ) -> Result<(), StoreError> {
            Err(down(aggregate, kind))
        }

        async fn ended_at(
            &self,
            _within: Option<&mut Transaction>,
            aggregate: &AggregateId,
            kind: AggregateType,
        ) -> Result<Option<OffsetDateTime>, StoreError> {
            Err(down(aggregate, kind))
        }

        async fn ended_before(
            &self,
            kind: AggregateType,
            _before: OffsetDateTime,
            _at_most: u64,
        ) -> Result<Vec<AggregateId>, StoreError> {
            Err(down(&AggregateId::from(String::new()), kind))
        }

        async fn streams(
            &self,
            kind: AggregateType,
            _after: Option<&AggregateId>,
            _at_most: u64,
        ) -> Result<Vec<AggregateId>, StoreError> {
            Err(down(&AggregateId::from(String::new()), kind))
        }
    }

    #[tokio::test]
    async fn a_store_that_is_down_is_a_failure_to_found() {
        // given: members kept in a store that is down
        let members = MembersService::new(
            Arc::new(DownStore),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        );

        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning should succeed");

        // expect: founding fails
        assert!(
            members
                .found(
                    &mut transaction,
                    &ProjectLink::from("project_1"),
                    ada(),
                    &Agent::System
                )
                .await
                .is_err()
        );
    }
}
