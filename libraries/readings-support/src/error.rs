use std::error::Error;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReadingCopiesError {
    #[error("what is kept of the reading copies could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl ReadingCopiesError {
    /// What is kept could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }

    /// A moment kept is no moment, so what is kept cannot be read.
    pub fn no_moment(microseconds: i64) -> Self {
        Self::Backend(format!("{microseconds} microseconds since the epoch are no moment").into())
    }
}
