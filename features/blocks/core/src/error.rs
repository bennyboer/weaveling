use eventsourcing::ServiceError;
use ids::InvalidId;
use registry::RegistryError;
use thiserror::Error;
use transacting::{Failure, LostRace};

use crate::block::BlockError;
use crate::catalog::CatalogError;

#[derive(Debug, Error)]
pub enum BlocksError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    Events(#[from] ServiceError<BlockError>),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("there is no such block")]
    BlockNotThere,
    #[error("only an account signed in blocks")]
    NoAccount,
    #[error("the link leads nowhere: it ran out, is not whole, or was never made here")]
    LinkNowhere,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for BlocksError {
    fn lost_race(&self) -> bool {
        matches!(self, BlocksError::Events(failure) if failure.lost_race())
    }
}
