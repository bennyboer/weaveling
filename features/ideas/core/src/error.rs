use access::AccessError;
use authorizing::AuthorizerError;
use eventsourcing::ServiceError;
use ids::InvalidId;
use limits::LimitReached;
use projects_support::ProjectsError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};
use trash_keeping::TrashError;

use crate::catalog::CatalogError;
use crate::idea::IdeaError;
use crate::title::InvalidIdeaTitle;

#[derive(Debug, Error)]
pub enum IdeasError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    InvalidTitle(#[from] InvalidIdeaTitle),
    #[error(transparent)]
    Events(#[from] ServiceError<IdeaError>),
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
    #[error(transparent)]
    Trash(#[from] TrashError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("only an author of the project may do this")]
    NotAnAuthor,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
}

impl LostRace for IdeasError {
    fn lost_race(&self) -> bool {
        matches!(self, IdeasError::Events(failure) if failure.lost_race())
    }
}
