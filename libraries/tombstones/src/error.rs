use std::error::Error;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TombstonesError {
    #[error("the tombstones could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl TombstonesError {
    /// The tombstones could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}
