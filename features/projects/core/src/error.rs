use access::AccessError;
use authorizing::AuthorizerError;
use eventsourcing::ServiceError;
use ids::InvalidId;
use limits::LimitReached;
use thiserror::Error;
use throttling::ThrottlesError;
use time::Duration;
use tombstones::TombstonesError;
use transacting::{Failure, LostRace};
use trash::TrashError;

use crate::catalog::CatalogError;
use crate::details::{InvalidBookLanguage, InvalidProjectDescription, InvalidQuotationMarks};
use crate::name::InvalidProjectName;
use crate::project::ProjectError;

#[derive(Debug, Error)]
pub enum ProjectsError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    InvalidName(#[from] InvalidProjectName),
    #[error(transparent)]
    InvalidLanguage(#[from] InvalidBookLanguage),
    #[error(transparent)]
    InvalidQuotation(#[from] InvalidQuotationMarks),
    #[error(transparent)]
    InvalidDescription(InvalidProjectDescription),
    #[error(transparent)]
    Events(#[from] ServiceError<ProjectError>),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error("only an owner of the project may do this")]
    NotAnOwner,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error(transparent)]
    Trash(#[from] TrashError),
    #[error("too many projects were started of late, the next one may be in {wait}")]
    TooOften { wait: Duration },
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
}

impl LostRace for ProjectsError {
    fn lost_race(&self) -> bool {
        matches!(self, ProjectsError::Events(failure) if failure.lost_race())
    }
}
