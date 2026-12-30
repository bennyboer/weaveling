use std::error::Error;

use async_trait::async_trait;
use rebuilds_support::RebuildRequestDTO;
use thiserror::Error;
use transactions::Transaction;

#[derive(Debug, Error)]
pub enum AskingError {
    #[error("the feature keeping the list could not be asked to rebuild it")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl AskingError {
    /// The backend that hands messages on failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Asks the feature that keeps a list to rebuild it from the start.
#[async_trait]
pub trait AskingForRebuilds: Send + Sync {
    /// Hands the request on, once the transaction given commits.
    async fn ask(
        &self,
        transaction: &mut Transaction,
        request: &RebuildRequestDTO,
    ) -> Result<(), AskingError>;
}
