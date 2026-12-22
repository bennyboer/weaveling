use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use email::EmailAddress;
use invitations_core::{
    CatalogError, InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest,
    Outcome, ProjectLink,
};
use time::OffsetDateTime;
use transacting::Transaction;

type Kept = BTreeMap<InvitationId, InvitationSummary>;

#[derive(Debug, Default)]
pub struct InMemoryInvitationCatalog {
    tombstones: Arc<RwLock<BTreeMap<InvitationId, OffsetDateTime>>>,
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryInvitationCatalog {
    pub fn new() -> Self {
        Self::default()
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
        let tombstones = self
            .tombstones
            .read()
            .expect("invitation catalog lock poisoned")
            .clone();
        let kept = self
            .kept
            .read()
            .expect("invitation catalog lock poisoned")
            .clone();
        let into_tombstones = self.tombstones.clone();
        let into_kept = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_tombstones
                .write()
                .expect("invitation catalog lock poisoned") = tombstones;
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
        self.undo_on_rollback(transaction)?;
        let tombstones = self
            .tombstones
            .read()
            .expect("invitation catalog lock poisoned");
        if tombstones.contains_key(&summary.id) {
            return Ok(());
        }
        let mut kept = self.write();
        if kept
            .get(&summary.id)
            .is_none_or(|known| known.version < summary.version)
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

    async fn forget(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut tombstones = self
            .tombstones
            .write()
            .expect("invitation catalog lock poisoned");
        tombstones.entry(*invitation).or_insert(at);
        self.write().remove(invitation);

        Ok(())
    }

    async fn forget_invitation_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut tombstones = self
            .tombstones
            .write()
            .expect("invitation catalog lock poisoned");
        let mut long_gone: Vec<(OffsetDateTime, InvitationId)> = tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(invitation, laid)| (*laid, *invitation))
            .collect();
        long_gone.sort();
        long_gone.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));

        for (_, invitation) in &long_gone {
            tombstones.remove(invitation);
        }

        Ok(u64::try_from(long_gone.len()).expect("a count of tombstones fits"))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use crate::InMemoryInvitationCatalog;
    use transacting::{InMemoryTransactions, Transactions};

    use crate::invitations_suite::Workbench;

    struct InMemory(InMemoryInvitationCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryInvitationCatalog;

        async fn setup() -> Self {
            Self(
                InMemoryInvitationCatalog::new(),
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
