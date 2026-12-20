use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use email::AddressDigest;
use eventsourcing::Version;
use guests_core::{BlockLink, CatalogError, MailBlocks};
use time::OffsetDateTime;
use transacting::Transaction;

/// A block as kept: whose it is, once heard, whether it is active, and as of which version.
#[derive(Debug, Clone)]
struct KeptBlock {
    address: Option<AddressDigest>,
    active: bool,
    version: Version,
}

#[derive(Debug, Clone, Default)]
struct Kept {
    blocks: HashMap<BlockLink, KeptBlock>,
    tombstones: HashMap<BlockLink, OffsetDateTime>,
}

/// The addresses that block mail from the instance, in memory.
#[derive(Debug, Default)]
pub struct InMemoryMailBlocks {
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryMailBlocks {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self.kept.read().expect("mail blocks lock poisoned").clone();
        let into = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("mail blocks lock poisoned") = kept;
        })
        .map_err(CatalogError::backend)
    }

    /// Keeps the block as told at the version given, unless it was forgotten;
    /// only a newer version changes whether it is active.
    fn settle(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        address: Option<&AddressDigest>,
        active: bool,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept.write().expect("mail blocks lock poisoned");
        if kept.tombstones.contains_key(id) {
            return Ok(());
        }
        let told = kept.blocks.entry(id.clone()).or_insert(KeptBlock {
            address: None,
            active,
            version,
        });
        if let Some(address) = address {
            told.address = Some(address.clone());
        }
        if version > told.version {
            told.active = active;
            told.version = version;
        }

        Ok(())
    }
}

#[async_trait]
impl MailBlocks for InMemoryMailBlocks {
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        address: &AddressDigest,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.settle(transaction, id, Some(address), true, version)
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
        let mut kept = self.kept.write().expect("mail blocks lock poisoned");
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
        let mut kept = self.kept.write().expect("mail blocks lock poisoned");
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

        Ok(u64::try_from(old.len()).unwrap_or(u64::MAX))
    }

    async fn blocks_mail(&self, address: &AddressDigest) -> Result<bool, CatalogError> {
        Ok(self
            .kept
            .read()
            .expect("mail blocks lock poisoned")
            .blocks
            .values()
            .any(|kept| kept.active && kept.address.as_ref() == Some(address)))
    }
}

#[cfg(test)]
mod tests {
    use transacting::{InMemoryTransactions, Transactions};

    use crate::mail_blocks_suite::Workbench;

    use super::*;

    struct InMemory {
        blocks: InMemoryMailBlocks,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryMailBlocks;

        async fn setup() -> Self {
            Self {
                blocks: InMemoryMailBlocks::new(),
                transactions: InMemoryTransactions::new(),
            }
        }

        fn store(&self) -> &InMemoryMailBlocks {
            &self.blocks
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::mail_blocks_suite::mail_blocks_conformance_tests!(InMemory);
}
