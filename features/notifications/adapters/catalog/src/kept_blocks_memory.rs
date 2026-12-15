use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use eventsourcing::Version;
use notifications_core::{Block, BlockLink, CatalogError, KeptBlocks};
use time::OffsetDateTime;
use transacting::Transaction;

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
    tombstones: HashMap<BlockLink, OffsetDateTime>,
}

/// The blocks notifications keeps a copy of, in memory.
#[derive(Debug, Default)]
pub struct InMemoryKeptBlocks {
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryKeptBlocks {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self.kept.read().expect("kept blocks lock poisoned").clone();
        let into = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("kept blocks lock poisoned") = kept;
        })
        .map_err(|failure| CatalogError::Backend(Box::new(failure)))
    }

    /// Keeps the block as told at the version given, unless it was forgotten;
    /// only a newer version changes whether it is active.
    fn settle(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: Option<&Block>,
        active: bool,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept.write().expect("kept blocks lock poisoned");
        if kept.tombstones.contains_key(id) {
            return Ok(());
        }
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
impl KeptBlocks for InMemoryKeptBlocks {
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.settle(transaction, id, Some(block), true, version)
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.settle(transaction, id, None, false, version)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept.write().expect("kept blocks lock poisoned");
        kept.blocks.remove(id);
        kept.tombstones.entry(id.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept.write().expect("kept blocks lock poisoned");
        let mut old: Vec<(OffsetDateTime, BlockLink)> = kept
            .tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(block, laid)| (*laid, block.clone()))
            .collect();
        old.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.as_str().cmp(b.1.as_str())));
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, block) in &old {
            kept.tombstones.remove(block);
        }

        Ok(old.len() as u64)
    }

    async fn is_blocked(&self, block: &Block) -> Result<bool, CatalogError> {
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
    use transacting::{InMemoryTransactions, Transactions};

    use crate::kept_blocks_suite::Workbench;

    use super::*;

    struct InMemory {
        blocks: InMemoryKeptBlocks,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKeptBlocks;

        async fn setup() -> Self {
            Self {
                blocks: InMemoryKeptBlocks::new(),
                transactions: InMemoryTransactions::new(),
            }
        }

        fn store(&self) -> &InMemoryKeptBlocks {
            &self.blocks
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::kept_blocks_conformance_tests!(InMemory);
}
