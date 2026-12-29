use access::AccessError;
use authorizing::AuthorizerError;
use thiserror::Error;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::redelivering::RedeliveringError;

#[derive(Debug, Error)]
pub enum RefusalsError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Redelivering(#[from] RedeliveringError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error("only an operator sees what was refused")]
    NotAnOperator,
    #[error("a change this old is not tried again, as what it was about may be gone for good")]
    TooLateToTryAgain,
}

impl LostRace for RefusalsError {
    fn lost_race(&self) -> bool {
        matches!(self, RefusalsError::Transaction(failure) if failure.lost_race())
    }
}
