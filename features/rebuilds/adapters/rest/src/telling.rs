use std::sync::Arc;

use async_trait::async_trait;
use live::Teller;
use rebuilds_core::{CatalogError, RebuildCatalog};
use rebuilds_support::ListRebuildDTO;
use serde_json::json;
use transactions::Transaction;

/// Whatever changed among the rebuilds; whoever follows them asks for them again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RebuildChanges;

/// The rebuilds, telling whoever follows them once a change is committed.
pub struct TellingRebuilds {
    kept: Arc<dyn RebuildCatalog>,
    teller: Arc<Teller<RebuildChanges>>,
}

impl TellingRebuilds {
    pub fn around(kept: Arc<dyn RebuildCatalog>, teller: Teller<RebuildChanges>) -> Self {
        Self {
            kept,
            teller: Arc::new(teller),
        }
    }
}

#[async_trait]
impl RebuildCatalog for TellingRebuilds {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        rebuild: &ListRebuildDTO,
    ) -> Result<(), CatalogError> {
        self.kept.keep(transaction, rebuild).await?;
        let teller = self.teller.clone();
        transaction.after_commit(async move {
            teller.tell(
                RebuildChanges,
                crate::REBUILDS,
                json!({ "name": "REBUILDS_CHANGED" }),
            );
        });

        Ok(())
    }

    async fn all(&self) -> Result<Vec<ListRebuildDTO>, CatalogError> {
        self.kept.all().await
    }

    async fn of(&self, list: &str) -> Result<Option<ListRebuildDTO>, CatalogError> {
        self.kept.of(list).await
    }

    async fn running(&self) -> Result<u64, CatalogError> {
        self.kept.running().await
    }
}
