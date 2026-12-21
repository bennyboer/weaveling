use thiserror::Error;
use transacting::{Failure, LostRace};

use crate::catalog::CatalogError;

#[derive(Debug, Error)]
pub enum RefusalsError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for RefusalsError {
    fn lost_race(&self) -> bool {
        matches!(self, RefusalsError::Transaction(failure) if failure.lost_race())
    }
}
