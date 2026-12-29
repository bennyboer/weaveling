use access::AccessError;
use authorizing::AuthorizerError;
use belongings::BelongingsError;
use eventsourcing::ServiceError;
use ids::InvalidId;
use projects_support::ProjectsError;
use registry::RegistryError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::outline::OutlineError;

#[derive(Debug, Error)]
pub enum OutlinesError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    Events(#[from] ServiceError<OutlineError>),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    Belongings(#[from] BelongingsError),
    #[error(transparent)]
    Projects(#[from] ProjectsError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("there is no such idea or scene in the outline's project")]
    AttachmentNotThere,
    #[error("only an author of the project may do this")]
    NotAnAuthor,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for OutlinesError {
    fn lost_race(&self) -> bool {
        matches!(self, OutlinesError::Events(failure) if failure.lost_race())
    }
}
