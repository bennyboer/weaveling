use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use assets_core::{
    AssetId, AssetUse, AssetUses, CatalogError, Holder, LAST_VERSION, Purpose, ReadingCopyLink,
};
use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use transacting::{Transaction, memory};

/// What a holder uses for one purpose as of a version: a set of assets, and when it was emptied.
#[derive(Debug, Clone)]
struct Uses {
    version: u64,
    assets: BTreeSet<AssetId>,
    gone_at: Option<OffsetDateTime>,
}

/// What the uses keep: each holder's uses by purpose, and until when each reading copy is open, at its version.
#[derive(Debug, Clone, Default)]
struct Kept {
    uses: HashMap<(Purpose, Holder), Uses>,
    copies: HashMap<ReadingCopyLink, (u64, Option<OffsetDateTime>)>,
}

#[derive(Debug, Default)]
pub struct InMemoryAssetUses {
    kept: Arc<Mutex<Kept>>,
}

impl InMemoryAssetUses {
    pub fn new() -> Self {
        Self::default()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().expect("the asset uses are not poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let before = self.kept().clone();
        let into = self.kept.clone();

        memory::undo_on_rollback(transaction, move || {
            *into.lock().expect("the asset uses are not poisoned") = before;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl AssetUses for InMemoryAssetUses {
    async fn keep_uses(
        &self,
        transaction: &mut Transaction,
        purpose: Purpose,
        by: &Holder,
        assets: &BTreeSet<AssetId>,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let newer = kept
            .uses
            .get(&(purpose, by.clone()))
            .is_none_or(|held| held.version < version.count());
        if newer {
            kept.uses.insert(
                (purpose, by.clone()),
                Uses {
                    version: version.count(),
                    assets: assets.clone(),
                    gone_at: assets.is_empty().then_some(at),
                },
            );
        }

        Ok(())
    }

    async fn uses_of(
        &self,
        _transaction: &mut Transaction,
        assets: &[AssetId],
    ) -> Result<Vec<(AssetId, AssetUse)>, CatalogError> {
        Ok(self
            .kept()
            .uses
            .iter()
            .flat_map(|((purpose, by), uses)| {
                uses.assets
                    .iter()
                    .filter(|asset| assets.contains(asset))
                    .map(|asset| {
                        (
                            *asset,
                            AssetUse {
                                purpose: *purpose,
                                by: by.clone(),
                            },
                        )
                    })
            })
            .collect())
    }

    async fn keep_reading_copy(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let deleted = kept
            .uses
            .get(&(Purpose::ReadingCopyImage, Holder::ReadingCopy(copy.clone())))
            .is_some_and(|uses| uses.version == LAST_VERSION.count());
        let newer = kept
            .copies
            .get(copy)
            .is_none_or(|(held, _)| *held <= version.count());
        if newer && !deleted {
            kept.copies
                .insert(copy.clone(), (version.count(), open_until));
        }

        Ok(())
    }

    async fn forget_reading_copy(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.kept().copies.remove(copy);

        Ok(())
    }

    async fn open_until_of(
        &self,
        _transaction: &mut Transaction,
        copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, Option<OffsetDateTime>>, CatalogError> {
        let kept = self.kept();

        Ok(copies
            .iter()
            .filter_map(|copy| {
                kept.copies
                    .get(copy)
                    .map(|(_, open_until)| (copy.clone(), *open_until))
            })
            .collect())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let mut old: Vec<(OffsetDateTime, (Purpose, Holder))> = kept
            .uses
            .iter()
            .filter_map(|(key, uses)| {
                uses.gone_at
                    .filter(|at| *at < before)
                    .map(|at| (at, key.clone()))
            })
            .collect();
        old.sort_by_key(|(at, _)| *at);
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, key) in &old {
            kept.uses.remove(key);
        }

        Ok(old.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::uses_suite::Workbench;

    struct InMemory(InMemoryAssetUses, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryAssetUses;

        async fn setup() -> Self {
            Self(InMemoryAssetUses::new(), InMemoryTransactions::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::uses_conformance_tests!(InMemory);
}
