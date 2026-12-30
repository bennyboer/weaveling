use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Version;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::id::ProjectId;
use crate::name::ProjectName;
use crate::project::Project;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    pub id: ProjectId,
    pub version: Version,
    pub name: ProjectName,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub trashed_until: Option<OffsetDateTime>,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of projects could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: each project's name, which someone wrote.
/// `project_summaries` keeps each project's name, its times, and until when it is in the trash.
/// The feature's `tombstones` keep which projects are gone, of the kind `project`.
/// Kept to list the projects.
/// Cleaned up: `catalogue-project` forgets a deleted project and leaves a tombstone.
/// `forget-old-project-tombstones` forgets tombstones after a while.
#[async_trait]
pub trait ProjectCatalog: Send + Sync {
    /// Keeps a project's summary, unless a newer version is kept or its tombstone is laid.
    /// A summary at the version kept is written again, so a rebuild mends what went wrong.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &ProjectSummary,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn all(&self) -> Result<Vec<ProjectSummary>, CatalogError>;

    async fn among(&self, ids: &[ProjectId]) -> Result<Vec<ProjectSummary>, CatalogError>;

    async fn in_the_trash(&self) -> Result<Vec<ProjectSummary>, CatalogError>;

    /// The ids of every project kept, those in the trash too, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<ProjectId>,
        at_most: usize,
    ) -> Result<Vec<ProjectId>, CatalogError>;

    /// How many projects are catalogued, in the trash or not.
    async fn count(&self) -> Result<u64, CatalogError>;
}

impl ProjectSummary {
    pub fn of(id: ProjectId, version: Version, project: &Project) -> Self {
        Self {
            id,
            version,
            name: project.name().clone(),
            created_at: project.created_at(),
            updated_at: project.updated_at(),
            trashed_until: project.trashed_until(),
        }
    }
}
