use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::{Block, BlockLink, KnownBlocks, KnownBlocksError};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// A block as kept: what it is, once heard, whether it is active, and as of which version.
#[derive(Debug, Clone)]
struct KeptBlock {
    block: Option<Block>,
    active: bool,
    version: Version,
}

#[derive(Debug, Clone, Default)]
struct Kept {
    blocks: HashMap<BlockLink, KeptBlock>,
}

/// The blocks a feature keeps a copy of, in memory.
#[derive(Debug)]
pub struct InMemoryKnownBlocks {
    kept: Arc<RwLock<Kept>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownBlocks {
    /// Keeps the blocks in memory, and lays their tombstones among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), KnownBlocksError> {
        let kept = self.kept.read().expect("kept blocks lock poisoned").clone();
        let into = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("kept blocks lock poisoned") = kept;
        })
        .map_err(KnownBlocksError::backend)
    }

    /// Keeps the block as told at the version given, unless it was forgotten;
    /// only a newer version changes whether it is active.
    async fn settle(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: Option<&Block>,
        active: bool,
        version: Version,
    ) -> Result<(), KnownBlocksError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(None, crate::TOMBSTONE_KIND, id.as_str())
            .await
            .map_err(KnownBlocksError::backend)?
        {
            return Ok(());
        }
        let mut kept = self.kept.write().expect("kept blocks lock poisoned");
        let told = kept.blocks.entry(id.clone()).or_insert(KeptBlock {
            block: None,
            active,
            version,
        });
        if let Some(block) = block {
            told.block = Some(block.clone());
        }
        if version > told.version {
            told.active = active;
            told.version = version;
        }

        Ok(())
    }
}

#[async_trait]
impl KnownBlocks for InMemoryKnownBlocks {
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), KnownBlocksError> {
        self.settle(transaction, id, Some(block), true, version)
            .await
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), KnownBlocksError> {
        self.settle(transaction, id, None, false, version).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), KnownBlocksError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, id.as_str(), at)
            .await
            .map_err(KnownBlocksError::backend)?;
        self.kept
            .write()
            .expect("kept blocks lock poisoned")
            .blocks
            .remove(id);

        Ok(())
    }

    async fn is_blocked(
        &self,
        _within: Option<&mut Transaction>,
        block: &Block,
    ) -> Result<bool, KnownBlocksError> {
        Ok(self
            .kept
            .read()
            .expect("kept blocks lock poisoned")
            .blocks
            .values()
            .any(|kept| kept.active && kept.block.as_ref() == Some(block)))
    }
}

#[cfg(test)]
mod tests {
    use transactions::{InMemoryTransactions, Transactions};

    use crate::suite::Workbench;

    use super::*;

    struct InMemory {
        blocks: InMemoryKnownBlocks,
        tombstones: InMemoryTombstones,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKnownBlocks;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self {
                blocks: InMemoryKnownBlocks::new(tombstones.clone()),
                tombstones,
                transactions: InMemoryTransactions::new(),
            }
        }

        fn store(&self) -> &InMemoryKnownBlocks {
            &self.blocks
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
