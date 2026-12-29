use access::AccessError;
use authorizing::AuthorizerError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::listed::AfterInvalid;

#[derive(Debug, Error)]
pub enum TrashError {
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
    #[error("only an author of the project may see its trash")]
    NotAnAuthor,
    #[error(transparent)]
    AfterInvalid(#[from] AfterInvalid),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for TrashError {
    fn lost_race(&self) -> bool {
        matches!(self, TrashError::Transaction(failure) if failure.lost_race())
    }
}
