use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::appearance::{Place, Subject};
use crate::link::{AssetLink, ProjectLink};

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of appearances could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: none, only ids.
/// `appearances` keeps where each idea or asset appears, in scenes and sections.
/// `subject_projects` and `place_projects` keep which project each belongs to.
/// `assets_told` keeps the version each place's assets were told at.
/// `known_trash`, of the kind `scene`, keeps whether each scene lies in the trash, and the scene's version that was told at.
/// A subject's appearance in a place in the trash is kept, but it is not among the subject's places until the place is restored.
/// The tombstones of what is gone are laid in the shared `tombstones` table, of the kinds `idea`, `asset`, `scene` and `section`.
/// Kept to show where an idea or an asset appears.
/// Cleaned up: `index-scene-appearances` forgets a deleted scene.
/// `index-outline-appearances` forgets a removed section.
/// `forget-appearances-of-discarded-idea` forgets a discarded idea.
/// `follow-assets-for-appearances` forgets a deleted asset.
/// `forget-appearances-of-deleted-project` forgets every place of a deleted project.
/// It leaves a tombstone of the project, so places of it heard late are not kept.
/// `forget-old-appearance-tombstones` forgets old tombstones, and then the projects of the subjects they were laid for.
#[async_trait]
pub trait AppearanceCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Replaces the assets a place holds with the assets told, at the version they were told at.
    /// An asset the place held before and no longer holds is forgotten there.
    /// Assets told at an older version than the last ones change nothing, so a late message cannot bring an asset back.
    async fn remember_assets(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        assets: &[AssetLink],
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget_subject(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_place(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError>;

    /// Forgets the project of each subject gone whose tombstone is forgotten.
    /// The project of a subject gone is kept as long as its tombstone, so who may hear of it is still known.
    async fn forget_projects_of_subjects_long_gone(
        &self,
        transaction: &mut Transaction,
    ) -> Result<(), CatalogError>;

    /// Notes whether a place lies in the trash, as told at the place's version.
    /// What was told at an older version than the last changes nothing, so a late message cannot undo a newer one.
    /// Does nothing for a place that is already forgotten.
    /// Returns the subjects that appear in the place, whose places changed with it.
    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Vec<Subject>, CatalogError>;

    /// Returns the places a subject appears in that belong to its own project.
    /// Places in the trash are left out.
    /// Returns none while the subject's project is unknown.
    async fn places_of(&self, subject: &Subject) -> Result<Vec<Place>, CatalogError>;

    async fn remember_project(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        project: &ProjectLink,
    ) -> Result<(), CatalogError>;

    async fn project_of(&self, subject: &Subject) -> Result<Option<ProjectLink>, CatalogError>;

    /// Forgets every place of a deleted project, the same way `forget_place` forgets one.
    /// Returns the subjects that appeared in those places.
    async fn forget_places_of_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError>;

    /// Stores which project a place belongs to, until the place is forgotten.
    /// Does nothing for a place that is already forgotten.
    async fn remember_place_project(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        project: &ProjectLink,
    ) -> Result<(), CatalogError>;
}
