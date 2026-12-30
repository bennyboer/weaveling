use std::sync::Arc;

use access::AccessAuthorizer;
use authorizing::Authorizer;
use clock::Clock;
use eventsourcing::Agent;
use messaging::ListenerName;
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::catalog::RefusalCatalog;
use crate::error::RefusalsError;
use crate::id::RefusalId;
use crate::redelivering::Redelivering;
use crate::refusal::{GivenUp, RefusalFilter, RefusalsFound, RefusalsSummary};

/// What the refusals keep of their own: the refusals, and the transactions they are written in.
pub struct RefusalsStores {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RefusalCatalog>,
}

#[derive(Clone)]
pub struct RefusalsCore {
    pub(crate) transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn RefusalCatalog>,
    redelivering: Arc<dyn Redelivering>,
    pub(crate) access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl RefusalsCore {
    pub fn new(
        stores: RefusalsStores,
        redelivering: Arc<dyn Redelivering>,
        access: AccessAuthorizer,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let RefusalsStores {
            transactions,
            catalog,
        } = stores;

        Self {
            transactions,
            catalog,
            redelivering,
            access,
            authorizer,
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

    /// Keeps a listener giving up on a message as the refusal `refusal`.
    /// Keeping the same one twice keeps it once.
    /// Once it was tried again and is gone, only the inbox keeps a late copy from bringing it back.
    pub async fn keep(
        &self,
        within: Option<&mut Transaction>,
        refusal: RefusalId,
        given_up: &GivenUp,
    ) -> Result<(), RefusalsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog.keep(transaction, refusal, given_up).await?;

            Ok::<_, RefusalsError>(())
        })
    }

    /// Forgets refusals too old to be tried again, at most `at_most` of each kind,
    /// and deletes whole those nobody acknowledged within `UNACKNOWLEDGED_KEPT_FOR`.
    /// It answers how many it forgot.
    pub async fn forget_old(&self, at_most: u64) -> Result<u64, RefusalsError> {
        let now = self.clock.now();
        let before = crate::refusal::retriable_since(now);
        let unacknowledged_before = now - crate::refusal::UNACKNOWLEDGED_KEPT_FOR;

        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_old(transaction, before, at_most)
                .await?;
            let deleted = self
                .catalog
                .forget_unacknowledged(transaction, unacknowledged_before, at_most)
                .await?;

            Ok::<_, RefusalsError>(forgotten + deleted)
        })
    }

    /// Marks a refusal as seen; one that is gone is no failure.
    pub async fn acknowledge(
        &self,
        refusal: RefusalId,
        agent: &Agent,
    ) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            self.catalog.acknowledge(transaction, refusal, now).await?;

            Ok::<_, RefusalsError>(())
        })
    }

    /// Hands one refusal back to the listener that refused it, and forgets it.
    /// One that is gone is no failure; one too old to try again is refused and kept.
    pub async fn try_again(&self, refusal: RefusalId, agent: &Agent) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            let Some(taken) = self.catalog.take_back(transaction, refusal).await? else {
                return Ok(());
            };
            if !taken.may_be_tried_again(now) {
                return Err(RefusalsError::TooLateToTryAgain);
            }
            self.redelivering
                .redeliver(transaction, &taken, now)
                .await?;

            Ok::<_, RefusalsError>(())
        })
    }

    /// Hands every refusal the filter matches back to the listener that refused it, the oldest first,
    /// and forgets them. Those too old to try again are kept.
    pub async fn try_again_all(
        &self,
        filter: &RefusalFilter,
        agent: &Agent,
    ) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            for taken in self.catalog.take_back_all(transaction, filter, now).await? {
                self.redelivering
                    .redeliver(transaction, &taken, now)
                    .await?;
            }

            Ok::<_, RefusalsError>(())
        })
    }

    /// Forgets one refusal that a rebuild of its listener's list settled.
    /// One that is gone, or that no rebuild settled, is left as it is.
    pub async fn let_go(&self, refusal: RefusalId, agent: &Agent) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.catalog.let_go(transaction, refusal).await?;

            Ok::<_, RefusalsError>(())
        })
    }

    /// Forgets every refusal the filter matches that a rebuild of its listener's list settled.
    pub async fn let_go_settled(
        &self,
        filter: &RefusalFilter,
        agent: &Agent,
    ) -> Result<(), RefusalsError> {
        self.assert_operator(agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.catalog.let_go_settled(transaction, filter).await?;

            Ok::<_, RefusalsError>(())
        })
    }

    /// Keeps that the lists these listeners keep were rebuilt from the start, by a rebuild that started at `from`.
    /// The refusals of their messages that happened before then are settled.
    pub async fn remember_rebuilt(
        &self,
        within: Option<&mut Transaction>,
        listeners: &[ListenerName],
        from: OffsetDateTime,
    ) -> Result<(), RefusalsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            for listener in listeners {
                self.catalog
                    .remember_rebuilt(transaction, listener, from)
                    .await?;
            }

            Ok::<_, RefusalsError>(())
        })
    }

    /// Whether the agent may see the refusals: an operator, or anyone where there are no accounts.
    pub async fn may_follow(&self, agent: &Agent) -> Result<bool, RefusalsError> {
        Ok(self.authorizer.operates(agent).await?)
    }

    /// Refuses unless the agent may see and act on the refusals.
    async fn assert_operator(&self, agent: &Agent) -> Result<(), RefusalsError> {
        if !self.may_follow(agent).await? {
            return Err(RefusalsError::NotAnOperator);
        }

        Ok(())
    }
}
