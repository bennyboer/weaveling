use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use guests_core::{
    CatalogError, PendingGuestInvitations, PendingInvitation, PendingInvitationId, Subject,
};
use time::OffsetDateTime;
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The people invited to subjects not heard of yet, in memory, in the order they were kept.
#[derive(Debug, Default)]
pub struct InMemoryPendingGuestInvitations {
    kept: Arc<RwLock<Vec<PendingInvitation>>>,
}

impl InMemoryPendingGuestInvitations {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self
            .kept
            .read()
            .expect("pending invitations lock poisoned")
            .clone();
        let into = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("pending invitations lock poisoned") = kept;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl PendingGuestInvitations for InMemoryPendingGuestInvitations {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        pending: &PendingInvitation,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.kept
            .write()
            .expect("pending invitations lock poisoned")
            .push(pending.clone());

        Ok(())
    }

    async fn pending_on(&self, subject: &Subject) -> Result<Vec<PendingInvitation>, CatalogError> {
        let mut pending: Vec<PendingInvitation> = self
            .kept
            .read()
            .expect("pending invitations lock poisoned")
            .iter()
            .filter(|pending| &pending.subject == subject)
            .cloned()
            .collect();
        pending.sort_by_key(|pending| pending.asked_at);

        Ok(pending)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &PendingInvitationId,
    ) -> Result<bool, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self
            .kept
            .write()
            .expect("pending invitations lock poisoned");
        let before = kept.len();
        kept.retain(|pending| &pending.id != id);

        Ok(kept.len() < before)
    }

    async fn forget_asked_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self
            .kept
            .write()
            .expect("pending invitations lock poisoned");
        let mut old: Vec<(OffsetDateTime, PendingInvitationId)> = kept
            .iter()
            .filter(|pending| pending.asked_at < before)
            .map(|pending| (pending.asked_at, pending.id))
            .collect();
        old.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.to_string().cmp(&b.1.to_string()))
        });
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        kept.retain(|pending| !old.iter().any(|(_, id)| id == &pending.id));

        Ok(u64::try_from(old.len()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use transactions::{InMemoryTransactions, Transactions};

    use crate::pending_suite::Workbench;

    use super::*;

    struct InMemory {
        pending: InMemoryPendingGuestInvitations,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryPendingGuestInvitations;

        async fn setup() -> Self {
            Self {
                pending: InMemoryPendingGuestInvitations::new(),
                transactions: InMemoryTransactions::new(),
            }
        }

        fn store(&self) -> &InMemoryPendingGuestInvitations {
            &self.pending
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::pending_suite::pending_conformance_tests!(InMemory);
}
