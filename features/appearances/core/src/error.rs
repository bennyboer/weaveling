use access::AccessError;
use authorizing::AuthorizerError;
use projects_support::ProjectsError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;

#[derive(Debug, Error)]
pub enum AppearancesError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    Projects(#[from] ProjectsError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error("there is no such idea or asset")]
    NotThere,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for AppearancesError {
    fn lost_race(&self) -> bool {
        matches!(self, AppearancesError::Transaction(failure) if failure.lost_race())
    }
}
