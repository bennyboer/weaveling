use access::AccessError;
use authorizing::AuthorizerError;
use thiserror::Error;
use transactions::{Failure, LostRace};

use crate::asking::AskingError;
use crate::catalog::CatalogError;

#[derive(Debug, Error)]
pub enum RebuildsError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Asking(#[from] AskingError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error("only an operator sees and starts the rebuilds")]
    NotAnOperator,
    #[error("no feature told of a list of this name")]
    UnknownList,
    #[error("this list is rebuilt already")]
    AlreadyRunning,
}

impl LostRace for RebuildsError {
    fn lost_race(&self) -> bool {
        matches!(self, RebuildsError::Transaction(failure) if failure.lost_race())
    }
}
