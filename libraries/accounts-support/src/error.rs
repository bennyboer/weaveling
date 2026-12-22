use std::error::Error;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AccountsError {
    #[error("what is kept of the accounts could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
    #[error("what is kept of the accounts cannot be read: {0}")]
    Unreadable(String),
}

impl AccountsError {
    /// What is kept could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}
