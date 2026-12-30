use access::AccessError;
use accounts_support::AccountsError;
use authorizing::AuthorizerError;
use eventsourcing::ServiceError;
use guests_support::GuestAccessError;
use ids::InvalidId;
use limits::{LimitReached, ThrottlesError};
use thiserror::Error;
use time::Duration;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::reading_copy::ReadingCopyError;
use crate::reading_copy_name::InvalidReadingCopyName;

#[derive(Debug, Error)]
pub enum ReadingsError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Events(#[from] ServiceError<ReadingCopyError>),
    #[error(transparent)]
    InvalidName(#[from] InvalidReadingCopyName),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    AccountNames(#[from] AccountsError),
    #[error(transparent)]
    GuestAccess(#[from] GuestAccessError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("there is no such reading copy")]
    ReadingCopyNotThere,
    #[error("what is to be shared is not in the work, or ends before it begins")]
    OutsideTheWork,
    #[error("only whoever made a reading copy, or an owner of its project, may change it")]
    NotYours,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error("too many reading copies were made of late, the next one may be in {wait}")]
    TooOften { wait: Duration },
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
}

impl LostRace for ReadingsError {
    fn lost_race(&self) -> bool {
        match self {
            ReadingsError::Transaction(failure) => failure.lost_race(),
            ReadingsError::Events(failure) => failure.lost_race(),
            _ => false,
        }
    }
}
