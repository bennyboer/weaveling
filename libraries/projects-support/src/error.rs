use std::error::Error;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProjectsError {
    #[error("what is kept of the projects could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl ProjectsError {
    /// What is kept could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}
