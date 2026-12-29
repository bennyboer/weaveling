use std::error::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use async_trait::async_trait;
use eventsourcing::Version;
use thiserror::Error;

use crate::id::IdeaId;
use crate::idea::{Idea, ProjectLink};
use crate::title::IdeaTitle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdeaSummary {
    pub id: IdeaId,
    pub version: Version,
    pub project: ProjectLink,
    pub title: IdeaTitle,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of ideas could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: each idea's title, which someone wrote.
/// `idea_summaries` keeps each idea's project and title.
/// The tombstone of an idea gone, of kind `idea`, is laid in the shared `tombstones` table.
/// Kept to list the ideas of a project.
/// Cleaned up: `catalogue-idea` forgets a discarded idea and leaves a tombstone.
/// `forget-old-idea-tombstones` forgets tombstones after a while.
#[async_trait]
pub trait IdeaCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &IdeaSummary,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<IdeaSummary>, CatalogError>;

    /// How many ideas of the project are listed.
    async fn count_in_project(&self, project: &ProjectLink) -> Result<usize, CatalogError>;

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<IdeaId>,
        at_most: usize,
    ) -> Result<Vec<IdeaSummary>, CatalogError>;
}

impl IdeaSummary {
    pub fn of(id: IdeaId, version: Version, idea: &Idea) -> Self {
        Self {
            id,
            version,
            project: idea.project().clone(),
            title: idea.title().clone(),
        }
    }
}
