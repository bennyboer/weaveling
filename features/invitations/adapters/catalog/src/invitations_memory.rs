use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use email::EmailAddress;
use invitations_core::{
    CatalogError, InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest,
    Outcome, ProjectLink,
};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::TOMBSTONE_KIND;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Kept = BTreeMap<InvitationId, InvitationSummary>;

#[derive(Debug)]
pub struct InMemoryInvitationCatalog {
    tombstones: InMemoryTombstones,
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryInvitationCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            tombstones,
            kept: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Kept> {
        self.kept.read().expect("invitation catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Kept> {
        self.kept.write().expect("invitation catalog lock poisoned")
    }

    fn listed(
        &self,
        project: Option<&ProjectLink>,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Vec<InvitationSummary> {
        self.read()
            .values()
            .rev()
            .filter(|summary| summary.stays_listed())
            .filter(|summary| summary.scope.project() == project)
            .filter(|summary| after.is_none_or(|after| summary.id < *after))
            .take(at_most)
            .cloned()
            .collect()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self
            .kept
            .read()
            .expect("invitation catalog lock poisoned")
            .clone();
        let into_kept = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("invitation catalog lock poisoned") = kept;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl InvitationCatalog for InMemoryInvitationCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &InvitationSummary,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(
                Some(&mut *transaction),
                TOMBSTONE_KIND,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept
            .get(&summary.id)
            .is_none_or(|known| known.version <= summary.version)
        {
            kept.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn listed_after(
        &self,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError> {
        Ok(self.listed(None, after, at_most))
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError> {
        Ok(self.listed(Some(project), after, at_most))
    }

    async fn open_to(&self, to: &EmailAddress) -> Result<Vec<InvitationSummary>, CatalogError> {
        Ok(self
            .read()
            .values()
            .rev()
            .filter(|summary| summary.to == *to && summary.outcome == Outcome::Open)
            .cloned()
            .collect())
    }

    async fn open_into(&self, project: &ProjectLink) -> Result<Vec<EmailAddress>, CatalogError> {
        let mut addresses: Vec<EmailAddress> = self
            .read()
            .values()
            .filter(|summary| {
                summary.outcome == Outcome::Open && summary.scope.project() == Some(project)
            })
            .map(|summary| summary.to.clone())
            .collect();
        addresses.sort_by(|one, other| one.as_str().cmp(other.as_str()));
        addresses.dedup();

        Ok(addresses)
    }

    async fn with_digest(
        &self,
        digest: &InvitationTokenDigest,
    ) -> Result<Option<InvitationSummary>, CatalogError> {
        Ok(self
            .read()
            .values()
            .find(|summary| summary.digest == *digest)
            .cloned())
    }

    async fn due_for_retiring(
        &self,
        now: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, CatalogError> {
        let kept = self.read();
        let mut due: Vec<&InvitationSummary> = kept
            .values()
            .filter(|summary| summary.retire_after < now)
            .collect();
        due.sort_by_key(|summary| summary.retire_after);

        Ok(due
            .into_iter()
            .take(at_most)
            .map(|summary| summary.id)
            .collect())
    }

    async fn ids_after(
        &self,
        after: Option<InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, CatalogError> {
        let mut found: Vec<InvitationId> = self
            .read()
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(InvitationId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().len() as u64)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, TOMBSTONE_KIND, &invitation.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        self.write().remove(invitation);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use crate::InMemoryInvitationCatalog;
    use crate::invitations_suite::Workbench;

    struct InMemory(
        InMemoryInvitationCatalog,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryInvitationCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryInvitationCatalog::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
