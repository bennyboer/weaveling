use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::refusal::Refusal;

#[derive(Debug, Error)]
pub enum RedeliveringError {
    #[error("the refused message could not be handed on again")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl RedeliveringError {
    /// The backend that hands messages on failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Hands a refused message back to the listener that refused it, and to nobody else.
#[async_trait]
pub trait Redelivering: Send + Sync {
    /// Hands the refusal's message on again, once the transaction given commits.
    async fn redeliver(
        &self,
        transaction: &mut Transaction,
        refusal: &Refusal,
        now: OffsetDateTime,
    ) -> Result<(), RedeliveringError>;
}
