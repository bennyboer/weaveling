use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use guests_core::{CatalogError, GuestId, GuestSession, GuestSessionDigest, GuestSessions};
use time::OffsetDateTime;
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The guests' sessions, in memory, by the digest of their tokens.
#[derive(Default, Clone)]
pub struct InMemoryGuestSessions {
    kept: Arc<Mutex<HashMap<GuestSessionDigest, GuestSession>>>,
}

impl InMemoryGuestSessions {
    pub fn new() -> Self {
        Self::default()
    }

    fn kept(&self) -> MutexGuard<'_, HashMap<GuestSessionDigest, GuestSession>> {
        self.kept
            .lock()
            .expect("the guests' sessions lock poisoned")
    }

    /// Puts back what was kept, should the transaction be rolled back.
    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let held = self.kept().clone();
        let into = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.lock().expect("the guests' sessions lock poisoned") = held;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl GuestSessions for InMemoryGuestSessions {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        session: &GuestSession,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.kept().insert(digest.clone(), session.clone());

        Ok(())
    }

    async fn find(
        &self,
        digest: &GuestSessionDigest,
    ) -> Result<Option<GuestSession>, CatalogError> {
        Ok(self.kept().get(digest).cloned())
    }

    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        until: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if let Some(session) = self.kept().get_mut(digest) {
            session.until = session.until.max(until);
        }

        Ok(())
    }

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.kept().remove(digest);

        Ok(())
    }

    async fn end_those_of(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        keeping: Option<&GuestSessionDigest>,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.kept()
            .retain(|digest, session| session.guest != *guest || Some(digest) == keeping);

        Ok(())
    }

    async fn forget_run_out_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let mut run_out: Vec<(OffsetDateTime, GuestSessionDigest)> = kept
            .iter()
            .filter(|(_, session)| session.until < before)
            .map(|(digest, session)| (session.until, digest.clone()))
            .collect();
        run_out.sort_by_key(|(until, _)| *until);
        run_out.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, digest) in &run_out {
            kept.remove(digest);
        }

        Ok(u64::try_from(run_out.len()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::InMemoryGuestSessions;
    use crate::sessions_suite::Workbench;

    struct InMemory(InMemoryGuestSessions, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Sessions = InMemoryGuestSessions;

        async fn setup() -> Self {
            Self(InMemoryGuestSessions::new(), InMemoryTransactions::new())
        }

        fn sessions(&self) -> &Self::Sessions {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::sessions_suite::sessions_conformance_tests!(InMemory);
}
