use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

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
/// The tombstone tables keep only what is gone, and since when.
/// Kept to show where an idea or an asset appears.
/// Cleaned up: `index-scene-appearances` forgets a deleted scene.
/// `index-outline-appearances` forgets a removed section.
/// `forget-appearances-of-discarded-idea` forgets a discarded idea.
/// `follow-assets-for-appearances` forgets a deleted asset.
/// `forget-appearances-of-deleted-project` forgets every place of a deleted project.
/// It leaves a tombstone of the project, so places of it heard late are not kept.
/// `forget-old-appearance-tombstones` forgets old tombstones.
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

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Returns the places a subject appears in that belong to its own project.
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
    /// It lays a tombstone of the project, which `forget_tombstones_laid_before` forgets with the others.
    /// Returns the subjects that appeared in those places.
    async fn forget_places_of_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError>;

    /// Whether the project's places were forgotten because it was deleted.
    /// Read in the transaction given, so a caller sees the tombstone it laid itself.
    async fn is_project_forgotten(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError>;

    /// Stores which project a place belongs to, until the place is forgotten.
    /// Does nothing for a place that is already forgotten.
    async fn remember_place_project(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        project: &ProjectLink,
    ) -> Result<(), CatalogError>;
}
