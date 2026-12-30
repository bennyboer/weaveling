use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use messaging::ListenerName;
use refusals_core::{
    CatalogError, GivenUp, Refusal, RefusalCatalog, RefusalFilter, RefusalId, RefusalsFound,
    RefusalsSummary,
};
use serde_json::Value;
use time::OffsetDateTime;
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Kept {
    refusals: BTreeMap<RefusalId, Refusal>,
    rebuilt_from: BTreeMap<ListenerName, OffsetDateTime>,
}

impl Kept {
    fn is_settled(&self, refusal: &Refusal) -> bool {
        self.rebuilt_from
            .get(&refusal.listener)
            .is_some_and(|from| refusal.is_settled_by(*from))
    }
}

#[derive(Debug, Default)]
pub struct InMemoryRefusalCatalog {
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryRefusalCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Kept> {
        self.kept.read().expect("refusal catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Kept> {
        self.kept.write().expect("refusal catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self.read().clone();
        let into_kept = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("refusal catalog lock poisoned") = kept;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl RefusalCatalog for InMemoryRefusalCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        given_up: &GivenUp,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;

        self.write().refusals.entry(refusal).or_insert(Refusal {
            id: refusal,
            listener: given_up.listener.clone(),
            message: given_up.message.clone(),
            attempts: given_up.attempts,
            why: given_up.why.clone(),
            given_up_at: given_up.at,
            acknowledged_at: None,
        });

        Ok(())
    }

    async fn found(
        &self,
        filter: &RefusalFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<RefusalsFound, CatalogError> {
        let kept = self.read();

        let mut counted = BTreeMap::<ListenerName, i64>::new();
        for refusal in kept
            .refusals
            .values()
            .filter(|refusal| filter.shows(refusal))
        {
            *counted.entry(refusal.listener.clone()).or_default() += 1;
        }
        let mut listeners: Vec<(ListenerName, i64)> = counted.into_iter().collect();
        listeners.sort_by_key(|(_, refused)| Reverse(*refused));

        let matching: Vec<&Refusal> = kept
            .refusals
            .values()
            .filter(|refusal| filter.matches(refusal))
            .collect();

        let shown: Vec<Refusal> = matching
            .iter()
            .rev()
            .take(usize::try_from(at_most).unwrap_or(0))
            .map(|refusal| (*refusal).clone())
            .collect();

        Ok(RefusalsFound {
            matching: matching.len() as i64,
            too_old: matching
                .iter()
                .filter(|refusal| !kept.is_settled(refusal) && !refusal.may_be_tried_again(now))
                .count() as i64,
            settled: matching
                .iter()
                .filter(|refusal| kept.is_settled(refusal))
                .count() as i64,
            rebuilt_from: kept
                .rebuilt_from
                .iter()
                .filter(|(listener, _)| shown.iter().any(|refusal| &refusal.listener == *listener))
                .map(|(listener, from)| (listener.clone(), *from))
                .collect(),
            refusals: shown,
            listeners,
        })
    }

    async fn summary(&self) -> Result<RefusalsSummary, CatalogError> {
        let kept = self.read();

        Ok(RefusalsSummary {
            any: !kept.refusals.is_empty(),
            newest_not_acknowledged: kept
                .refusals
                .values()
                .filter(|refusal| refusal.acknowledged_at.is_none())
                .map(|refusal| refusal.id)
                .max(),
        })
    }

    async fn take_back_all(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
        now: OffsetDateTime,
    ) -> Result<Vec<Refusal>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let taken: Vec<RefusalId> = kept
            .refusals
            .values()
            .filter(|refusal| filter.matches(refusal) && refusal.may_be_tried_again(now))
            .map(|refusal| refusal.id)
            .collect();

        Ok(taken
            .iter()
            .filter_map(|refusal| kept.refusals.remove(refusal))
            .collect())
    }

    async fn take_back(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<Option<Refusal>, CatalogError> {
        self.undo_on_rollback(transaction)?;

        Ok(self.write().refusals.remove(&refusal))
    }

    async fn remember_rebuilt(
        &self,
        transaction: &mut Transaction,
        listener: &ListenerName,
        from: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;

        let mut kept = self.write();
        let kept_from = kept.rebuilt_from.entry(listener.clone()).or_insert(from);
        *kept_from = (*kept_from).max(from);

        Ok(())
    }

    async fn let_go(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<bool, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let settled = kept
            .refusals
            .get(&refusal)
            .is_some_and(|found| kept.is_settled(found));
        if settled {
            kept.refusals.remove(&refusal);
        }

        Ok(settled)
    }

    async fn let_go_settled(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let settled: Vec<RefusalId> = kept
            .refusals
            .values()
            .filter(|refusal| filter.matches(refusal) && kept.is_settled(refusal))
            .map(|refusal| refusal.id)
            .collect();
        for refusal in &settled {
            kept.refusals.remove(refusal);
        }

        Ok(settled.len() as u64)
    }

    async fn acknowledge(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;

        if let Some(found) = self.write().refusals.get_mut(&refusal) {
            found.acknowledged_at.get_or_insert(at);
        }

        Ok(())
    }

    async fn forget_old(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let mut deleted = 0;
        kept.refusals.retain(|_, refusal| {
            let gone = refusal.message.occurred_at < before
                && refusal.acknowledged_at.is_some()
                && deleted < at_most;
            if gone {
                deleted += 1;
            }

            !gone
        });

        let blanked = kept
            .refusals
            .values_mut()
            .filter(|refusal| {
                refusal.message.occurred_at < before
                    && refusal.acknowledged_at.is_none()
                    && !refusal.message.payload.is_null()
            })
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .map(|refusal| refusal.message.payload = Value::Null)
            .count();

        Ok(deleted + u64::try_from(blanked).expect("a count of refusals fits"))
    }

    async fn forget_unacknowledged(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let mut deleted = 0;
        kept.refusals.retain(|_, refusal| {
            let gone = refusal.message.occurred_at < before
                && refusal.acknowledged_at.is_none()
                && deleted < at_most;
            if gone {
                deleted += 1;
            }

            !gone
        });

        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryRefusalCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryRefusalCatalog;

        async fn setup() -> Self {
            Self(InMemoryRefusalCatalog::new(), InMemoryTransactions::new())
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::suite::conformance_tests!(InMemory);
}
