use eventsourcing::ServiceError;
use ids::InvalidId;
use projects_support::ProjectsError;
use registry::RegistryError;
use thiserror::Error;
use throttling::ThrottlesError;
use time::Duration;
use tombstones::TombstonesError;
use transacting::{Failure, LostRace};

use crate::block::BlockError;
use crate::catalog::CatalogError;

#[derive(Debug, Error)]
pub enum BlocksError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    Events(#[from] ServiceError<BlockError>),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Projects(#[from] ProjectsError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("the project is not known here yet")]
    ProjectNotKnownYet,
    #[error("there is no such block")]
    BlockNotThere,
    #[error("only an account signed in blocks")]
    NoAccount,
    #[error("a project is blocked only from inviting, and the instance only from mailing")]
    NotBlockable,
    #[error("the link leads nowhere: it ran out, is not whole, or was never made here")]
    LinkNowhere,
    #[error("what was given is no address")]
    AddressUnreadable,
    #[error("a link was asked for this address too often lately; ask again in {wait}")]
    TriesHeldBack { wait: Duration },
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for BlocksError {
    fn lost_race(&self) -> bool {
        matches!(self, BlocksError::Events(failure) if failure.lost_race())
    }
}
