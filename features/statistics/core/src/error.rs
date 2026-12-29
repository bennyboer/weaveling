use access::AccessError;
use authorizing::AuthorizerError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;

#[derive(Debug, Error)]
pub enum StatisticsError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for StatisticsError {
    fn lost_race(&self) -> bool {
        matches!(self, StatisticsError::Transaction(failure) if failure.lost_race())
    }
}
