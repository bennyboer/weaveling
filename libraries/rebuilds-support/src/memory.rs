use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use transactions::Transaction;

use crate::{RebuildRuns, Run, RunsError};

/// The rebuilds of a feature's lists, in memory.
/// What a transaction kept is undone when it rolls back.
#[derive(Clone, Debug, Default)]
pub struct InMemoryRebuildRuns {
    runs: Arc<RwLock<HashMap<String, Run>>>,
}

impl InMemoryRebuildRuns {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl RebuildRuns for InMemoryRebuildRuns {
    async fn run_of(&self, list: &str) -> Result<Option<Run>, RunsError> {
        Ok(self
            .runs
            .read()
            .expect("rebuilds lock poisoned")
            .get(list)
            .cloned())
    }

    async fn keep(
        &self,
        transaction: &mut Transaction,
        run: &Run,
        kept_at: Option<u64>,
    ) -> Result<bool, RunsError> {
        let before = self.runs.read().expect("rebuilds lock poisoned").clone();
        let now_at = before
            .get(&run.rebuild.list)
            .map(|kept| kept.rebuild.changes);
        if now_at != kept_at {
            return Ok(false);
        }
        let into_runs = self.runs.clone();
        transactions::memory::undo_on_rollback(transaction, move || {
            *into_runs.write().expect("rebuilds lock poisoned") = before;
        })
        .map_err(RunsError::backend)?;
        self.runs
            .write()
            .expect("rebuilds lock poisoned")
            .insert(run.rebuild.list.clone(), run.clone());

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory {
        store: InMemoryRebuildRuns,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryRebuildRuns;

        async fn setup() -> Self {
            Self {
                store: InMemoryRebuildRuns::new(),
                transactions: InMemoryTransactions::new(),
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
