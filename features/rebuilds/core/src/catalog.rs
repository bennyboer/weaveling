use std::error::Error;

use async_trait::async_trait;
use rebuilds_support::ListRebuildDTO;
use thiserror::Error;
use transactions::Transaction;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of rebuilds could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: the account of an operator who started a rebuild.
/// `list_rebuilds` keeps how the rebuild of each list stands, as its feature last told it.
/// The entries that failed are named by their ids alone.
/// Kept so an operator can see which lists are rebuilt and how far each is.
/// Cleaned up: each list keeps one row, replaced whenever its feature tells it again.
/// An operator's account stays until a later run of the list takes its place.
/// A list taken out of Weaveling keeps its last row.
#[async_trait]
pub trait RebuildCatalog: Send + Sync {
    /// Keeps how a list's rebuild stands, unless what is kept changed later.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        rebuild: &ListRebuildDTO,
    ) -> Result<(), CatalogError>;

    /// Every list kept, by its feature and then its name.
    async fn all(&self) -> Result<Vec<ListRebuildDTO>, CatalogError>;

    /// The list of this name, if one is kept.
    async fn of(&self, list: &str) -> Result<Option<ListRebuildDTO>, CatalogError>;

    /// How many lists are rebuilt now or wait to be.
    async fn running(&self) -> Result<u64, CatalogError>;
}
