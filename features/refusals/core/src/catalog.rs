use std::error::Error;

use async_trait::async_trait;
use messaging::ListenerName;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::id::RefusalId;
use crate::refusal::{GivenUp, Refusal, RefusalFilter, RefusalsFound, RefusalsSummary};

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of refusals could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: whatever the features put in the messages a listener gave up on.
/// `refusals` keeps each such message with its listener, its attempts and why it was refused.
/// Kept so an operator can see what was refused and have it tried again.
/// Cleaned up: a refusal is taken back when it is tried again, so it is gone.
/// One settled by a rebuild of its listener's list is gone once an operator lets it go.
/// `forget-old-refusals` acts on refusals whose message is older than `RETRIABLE_FOR`.
/// It deletes an acknowledged one.
/// An unacknowledged one only loses its message's payload.
/// The rest of it stays until someone acknowledges it,
/// or until its message is older than `UNACKNOWLEDGED_KEPT_FOR`, when `forget-old-refusals` deletes it whole.
///
/// `refusals_rebuilt` keeps, for each listener, when the last rebuild of its list started. It holds no personal data.
/// Kept so a refusal given up before that rebuild is shown as settled.
/// Cleaned up: never. Each listener has one row, moved on by each later rebuild.
#[async_trait]
pub trait RefusalCatalog: Send + Sync {
    /// Keeps a listener giving up on a message as the refusal `refusal`.
    /// Keeping the same refusal again keeps it once, as it was first kept.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        given_up: &GivenUp,
    ) -> Result<(), CatalogError>;

    /// The refusals the filter matches, the newest first by their ids, at most `at_most` of them.
    /// Those settled by a rebuild count as settled, not as too old.
    async fn found(
        &self,
        filter: &RefusalFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<RefusalsFound, CatalogError>;

    async fn summary(&self) -> Result<RefusalsSummary, CatalogError>;

    /// Takes back every refusal the filter matches that may still be tried again.
    /// They are gone from the catalog and come back the oldest first, to be tried in that order.
    async fn take_back_all(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
        now: OffsetDateTime,
    ) -> Result<Vec<Refusal>, CatalogError>;

    /// Takes back one refusal to be tried again, or nothing if it is not there.
    async fn take_back(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<Option<Refusal>, CatalogError>;

    /// Keeps that the list a listener keeps was rebuilt from the start, by a rebuild that started at `from`.
    /// An earlier start than the one kept changes nothing.
    async fn remember_rebuilt(
        &self,
        transaction: &mut Transaction,
        listener: &ListenerName,
        from: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets one refusal if a rebuild of its listener's list settled it, and tells whether it did.
    async fn let_go(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<bool, CatalogError>;

    /// Forgets every refusal the filter matches that a rebuild of its listener's list settled,
    /// and tells how many.
    async fn let_go_settled(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
    ) -> Result<u64, CatalogError>;

    /// Marks a refusal as seen, keeping the first moment if it was marked before.
    async fn acknowledge(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets old refusals, whose message happened before `before`.
    /// It forgets at most `at_most` of each kind.
    ///
    /// A refusal this old is too old to be tried again.
    /// It is only kept to record what it was about.
    /// An acknowledged one is deleted completely, since its alarm has been noticed.
    /// An unacknowledged one only loses its payload.
    /// The refusal itself is kept for whoever reads why it was refused.
    async fn forget_old(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Deletes whole the refusals nobody acknowledged whose message happened before `before`,
    /// at most `at_most` of them, with why they were refused. Returns how many it deleted.
    async fn forget_unacknowledged(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;
}
