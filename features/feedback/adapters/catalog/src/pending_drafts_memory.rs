use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use feedback_core::{CatalogError, FeedbackId, PendingDraft, PendingDraftCatalog, ReadingCopyLink};
use time::OffsetDateTime;
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The drafts waiting on a reading copy not heard of yet, in memory.
#[derive(Debug, Default)]
pub struct InMemoryPendingDraftCatalog {
    drafts: Arc<RwLock<Vec<PendingDraft>>>,
}

impl InMemoryPendingDraftCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Vec<PendingDraft>> {
        self.drafts.read().expect("pending drafts lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Vec<PendingDraft>> {
        self.drafts.write().expect("pending drafts lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let drafts = self.read().clone();
        let into = self.drafts.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("pending drafts lock poisoned") = drafts;
        })
        .map_err(CatalogError::backend)
    }

    /// The drafts kept that hold, oldest first.
    fn oldest_first(&self, holding: impl Fn(&PendingDraft) -> bool) -> Vec<PendingDraft> {
        let mut found: Vec<PendingDraft> = self
            .read()
            .iter()
            .filter(|draft| holding(draft))
            .cloned()
            .collect();
        found.sort_by_key(|draft| (draft.written_at, draft.id));

        found
    }
}

#[async_trait]
impl PendingDraftCatalog for InMemoryPendingDraftCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        draft: &PendingDraft,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut drafts = self.write();
        drafts.retain(|kept| kept.id != draft.id);
        drafts.push(draft.clone());

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        draft: &FeedbackId,
    ) -> Result<bool, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut drafts = self.write();
        let before = drafts.len();
        drafts.retain(|kept| &kept.id != draft);

        Ok(drafts.len() < before)
    }

    async fn found(&self, draft: &FeedbackId) -> Result<Option<PendingDraft>, CatalogError> {
        Ok(self.read().iter().find(|kept| &kept.id == draft).cloned())
    }

    async fn waiting_on(
        &self,
        _transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<Vec<PendingDraft>, CatalogError> {
        Ok(self.oldest_first(|draft| draft.reading_copy().as_ref() == Some(copy)))
    }

    async fn begun_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<PendingDraft>, CatalogError> {
        let mut found = self.oldest_first(|draft| draft.written_at < before);
        found.truncate(at_most);

        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(
        InMemoryPendingDraftCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryPendingDraftCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryPendingDraftCatalog::new(),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::pending_drafts_suite::pending_drafts_conformance_tests!(InMemory);
}
