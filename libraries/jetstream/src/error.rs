use std::error::Error;

use thiserror::Error;

use crate::Untranslatable;

#[derive(Debug, Error)]
pub enum JetStreamError {
    #[error("the root `{0}` is no name a stream can have: only letters, digits, `-` and `_`")]
    Misnamed(String),
    #[error("the NATS server could not be reached")]
    Unreachable(#[source] Box<dyn Error + Send + Sync>),
    #[error("the stream or a consumer could not be declared")]
    Undeclared(#[source] Box<dyn Error + Send + Sync>),
    #[error(transparent)]
    Untranslatable(#[from] Untranslatable),
}

impl JetStreamError {
    /// The NATS server could not be reached, for the reason given.
    pub fn unreachable(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Unreachable(Box::new(failure))
    }

    /// The stream or a consumer could not be declared, for the reason given.
    pub fn undeclared(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Undeclared(Box::new(failure))
    }
}
