use std::sync::Arc;

use clock::Clock;
use eventsourcing::Agent;
use transacting::Transactions;

use crate::catalog::RefusalCatalog;
use crate::error::RefusalsError;
use crate::id::RefusalId;
use crate::refusal::{RefusalFilter, RefusalsFound, RefusalsSummary};

/// What the refusals keep of their own: the refusals, and the transactions they are written in.
pub struct RefusalsStores {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RefusalCatalog>,
}

#[derive(Clone)]
pub struct RefusalsCore {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn RefusalCatalog>,
    clock: Arc<dyn Clock>,
}

impl RefusalsCore {
    pub fn new(stores: RefusalsStores, clock: Arc<dyn Clock>) -> Self {
        let RefusalsStores {
            transactions,
            catalog,
        } = stores;

        Self {
            transactions,
            catalog,
            clock,
        }
    }

    /// The refusals the filter matches, the newest first, at most `at_most` of them.
    pub async fn found(
        &self,
        filter: &RefusalFilter,
        at_most: i64,
        agent: &Agent,
    ) -> Result<RefusalsFound, RefusalsError> {
        self.assert_operator(agent).await?;

        Ok(self
            .catalog
            .found(filter, self.clock.now(), at_most)
            .await?)
    }

    pub async fn summary(&self, agent: &Agent) -> Result<RefusalsSummary, RefusalsError> {
        self.assert_operator(agent).await?;

        Ok(self.catalog.summary().await?)
    }

    /// Marks a refusal as seen; one that is gone is no failure.
    pub async fn acknowledge(
        &self,
        refusal: RefusalId,
        agent: &Agent,
    ) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;
        let now = self.clock.now();

        transacting::retrying!(&*self.transactions, |transaction| {
            self.catalog.acknowledge(transaction, refusal, now).await?;

            Ok::<_, RefusalsError>(())
        })
    }

    /// Hands one refusal back to its listener; one that is gone is no failure.
    pub async fn try_again(&self, _refusal: RefusalId, agent: &Agent) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;

        // TODO B4a3: take it back and publish it on redeliver.<listener>, unless it is too old
        Ok(())
    }

    /// Hands every refusal the filter matches back to its listener, the oldest first,
    /// leaving those too old to try again.
    pub async fn try_again_all(
        &self,
        _filter: &RefusalFilter,
        agent: &Agent,
    ) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;

        // TODO B4a3: take them back and publish each on redeliver.<listener>
        Ok(())
    }

    /// Whether the agent may follow the refusals live.
    pub async fn may_follow(&self, _agent: &Agent) -> Result<bool, RefusalsError> {
        // TODO B4a3: only an operator, when there are accounts
        Ok(true)
    }

    /// Refuses unless the agent may see and act on the refusals.
    async fn assert_operator(&self, agent: &Agent) -> Result<(), RefusalsError> {
        self.may_follow(agent).await?;

        // TODO B4a3: refuse anyone but an operator, when there are accounts
        Ok(())
    }
}
