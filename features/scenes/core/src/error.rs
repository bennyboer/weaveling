use access::AccessError;
use authorizing::AuthorizerError;
use belongings::BelongingsError;
use eventsourcing::Version;
use ids::InvalidId;
use limits::LimitReached;
use projects_support::ProjectsError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};
use trash_keeping::TrashError;

use crate::{CatalogError, InvalidSceneTitle, QuotationRestylingTaskError, SceneId, StoreError};

#[derive(Debug, Error)]
pub enum ScenesError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    Untitled(#[from] InvalidSceneTitle),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Tasks(#[from] QuotationRestylingTaskError),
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
    #[error(transparent)]
    Trash(#[from] TrashError),
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("there is no such idea in the scene's project")]
    IdeaNotThere,
    #[error("only an author of the project may do this")]
    NotAnAuthor,
    #[error("a scene in the trash accepts no changes but being restored or purged")]
    Trashed,
    #[error("a scene not in the trash cannot be restored or purged")]
    NotTrashed,
    #[error("scene {scene} has moved on from version {expected}")]
    Outdated { scene: SceneId, expected: Version },
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
}

impl LostRace for ScenesError {
    fn lost_race(&self) -> bool {
        matches!(self, ScenesError::Transaction(failure) if failure.lost_race())
    }
}
