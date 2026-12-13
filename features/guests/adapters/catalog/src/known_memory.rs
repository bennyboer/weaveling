use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use guests_core::{
    CatalogError, KnownProjectGuestCatalog, KnownProjectGuestId, KnownProjectGuestSummary,
    ProjectLink,
};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

#[derive(Debug, Clone, Default)]
struct Known {
    kept: HashMap<KnownProjectGuestId, KnownProjectGuestSummary>,
    /// The known guests forgotten, and when their tombstones were laid.
    forgotten: HashMap<KnownProjectGuestId, OffsetDateTime>,
}

/// The guests each project knows, in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjectGuestCatalog {
    known: Arc<RwLock<Known>>,
}

impl InMemoryKnownProjectGuestCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Known> {
        self.known
            .read()
            .expect("known project guests lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Known> {
        self.known
            .write()
            .expect("known project guests lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let known = self.read().clone();
        let into = self.known.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known project guests lock poisoned") = known;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl KnownProjectGuestCatalog for InMemoryKnownProjectGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &KnownProjectGuestSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut known = self.write();
        if known
            .forgotten
            .get(&summary.id)
            .is_some_and(|forgotten_at| summary.last_contacted_at < *forgotten_at)
        {
            return Ok(());
        }
        if known
            .kept
            .get(&summary.id)
            .is_none_or(|kept| kept.version < summary.version)
        {
            known.kept.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut held = self.write();
        held.kept.remove(known);
        held.forgotten.insert(*known, at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut held = self.write();
        let mut due: Vec<(OffsetDateTime, KnownProjectGuestId)> = held
            .forgotten
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(known, laid_at)| (*laid_at, *known))
            .collect();
        due.sort();
        due.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, known) in &due {
            held.forgotten.remove(known);
        }

        Ok(u64::try_from(due.len()).unwrap_or(u64::MAX))
    }

    async fn reachable_in(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<KnownProjectGuestSummary>, CatalogError> {
        let mut reachable: Vec<KnownProjectGuestSummary> = self
            .read()
            .kept
            .values()
            .filter(|summary| &summary.project == project && summary.reachable)
            .cloned()
            .collect();
        reachable.sort_by_key(|summary| (summary.last_contacted_at, summary.id));

        Ok(reachable)
    }
}

#[cfg(test)]
mod tests {
    use email::EmailAddress;
    use eventsourcing::Version;
    use guests_core::KnownAs;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;

    fn priya_at(version: u64, last_contacted_at: i64) -> KnownProjectGuestSummary {
        let project = ProjectLink::from("project_loom");
        let who = KnownAs::Address(EmailAddress::new("priya@example.org").expect("an address"));

        KnownProjectGuestSummary {
            id: KnownProjectGuestId::of(&project, &who),
            version: Version::of(version),
            project,
            who,
            reachable: true,
            last_contacted_at: clock::at(last_contacted_at),
        }
    }

    async fn listed(catalog: &InMemoryKnownProjectGuestCatalog) -> Vec<Version> {
        catalog
            .reachable_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed")
            .iter()
            .map(|summary| summary.version)
            .collect()
    }

    #[tokio::test]
    async fn a_known_guest_heard_of_late_after_being_forgotten_is_listed_only_once_they_join_again()
    {
        // given: priya kept at version 2, and forgotten later
        let catalog = InMemoryKnownProjectGuestCatalog::new();
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("a transaction begins");
        catalog
            .remember(&mut transaction, &priya_at(2, 1_000))
            .await
            .expect("remembering should succeed");
        catalog
            .forget(&mut transaction, &priya_at(2, 1_000).id, clock::at(2_000))
            .await
            .expect("forgetting should succeed");

        // when: how she stood at version 3, before she was forgotten, is heard of late
        catalog
            .remember(&mut transaction, &priya_at(3, 1_500))
            .await
            .expect("remembering should succeed");

        // then: she is not listed again
        assert!(listed(&catalog).await.is_empty());

        // when: she joins again after it, her events beginning anew
        catalog
            .remember(&mut transaction, &priya_at(1, 3_000))
            .await
            .expect("remembering should succeed");

        // then: she is listed anew
        assert_eq!(listed(&catalog).await, [Version::of(1)]);
        // and: an older version heard of late changes nothing
        catalog
            .remember(&mut transaction, &priya_at(0, 2_500))
            .await
            .expect("remembering should succeed");
        assert_eq!(listed(&catalog).await, [Version::of(1)]);
    }
}
