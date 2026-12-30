use std::sync::Arc;

use async_trait::async_trait;
use live::Teller;
use messaging::ListenerName;
use refusals_core::{
    CatalogError, GivenUp, Refusal, RefusalCatalog, RefusalFilter, RefusalId, RefusalsFound,
    RefusalsSummary,
};
use serde_json::json;
use time::OffsetDateTime;
use transactions::Transaction;

/// Whatever changed among the refusals; whoever follows them asks for them again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefusalChanges;

/// The refusals, telling whoever follows them once a change is committed.
pub struct TellingRefusals {
    kept: Arc<dyn RefusalCatalog>,
    teller: Arc<Teller<RefusalChanges>>,
}

impl TellingRefusals {
    pub fn around(kept: Arc<dyn RefusalCatalog>, teller: Teller<RefusalChanges>) -> Self {
        Self {
            kept,
            teller: Arc::new(teller),
        }
    }

    fn tell_after(&self, transaction: &mut Transaction) {
        let teller = self.teller.clone();
        transaction.after_commit(async move {
            teller.tell(
                RefusalChanges,
                crate::REFUSALS,
                json!({ "name": "REFUSALS_CHANGED" }),
            );
        });
    }
}

#[async_trait]
impl RefusalCatalog for TellingRefusals {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        given_up: &GivenUp,
    ) -> Result<(), CatalogError> {
        self.kept.keep(transaction, refusal, given_up).await?;
        self.tell_after(transaction);

        Ok(())
    }

    async fn found(
        &self,
        filter: &RefusalFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<RefusalsFound, CatalogError> {
        self.kept.found(filter, now, at_most).await
    }

    async fn summary(&self) -> Result<RefusalsSummary, CatalogError> {
        self.kept.summary().await
    }

    async fn take_back_all(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
        now: OffsetDateTime,
    ) -> Result<Vec<Refusal>, CatalogError> {
        let taken = self.kept.take_back_all(transaction, filter, now).await?;
        if !taken.is_empty() {
            self.tell_after(transaction);
        }

        Ok(taken)
    }

    async fn take_back(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<Option<Refusal>, CatalogError> {
        let taken = self.kept.take_back(transaction, refusal).await?;
        if taken.is_some() {
            self.tell_after(transaction);
        }

        Ok(taken)
    }

    async fn remember_rebuilt(
        &self,
        transaction: &mut Transaction,
        listener: &ListenerName,
        from: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept
            .remember_rebuilt(transaction, listener, from)
            .await?;
        self.tell_after(transaction);

        Ok(())
    }

    async fn let_go(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<bool, CatalogError> {
        let let_go = self.kept.let_go(transaction, refusal).await?;
        if let_go {
            self.tell_after(transaction);
        }

        Ok(let_go)
    }

    async fn let_go_settled(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
    ) -> Result<u64, CatalogError> {
        let let_go = self.kept.let_go_settled(transaction, filter).await?;
        if let_go > 0 {
            self.tell_after(transaction);
        }

        Ok(let_go)
    }

    async fn acknowledge(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.acknowledge(transaction, refusal, at).await?;
        self.tell_after(transaction);

        Ok(())
    }

    async fn forget_old(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept.forget_old(transaction, before, at_most).await
    }

    async fn forget_unacknowledged(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept
            .forget_unacknowledged(transaction, before, at_most)
            .await
    }
}
