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
    pub in_the_trash: bool,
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
/// `idea_summaries` keeps each idea's project and title, and whether it is in the trash.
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

    /// How many ideas the project holds, with or without those in the trash.
    async fn count_in_project(
        &self,
        project: &ProjectLink,
        trash: InTheTrash,
    ) -> Result<usize, CatalogError>;

    /// At most so many of the project's ideas, with or without those in the trash, those after the one named,
    /// in the order of their ids.
    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<IdeaId>,
        at_most: usize,
        trash: InTheTrash,
    ) -> Result<Vec<IdeaSummary>, CatalogError>;
}

/// Whether the ideas in the trash are among those a project's ideas are counted or listed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InTheTrash {
    Included,
    LeftOut,
}

impl InTheTrash {
    /// Whether an idea, in the trash or not, is among them.
    pub fn takes_in(self, summary: &IdeaSummary) -> bool {
        self == InTheTrash::Included || !summary.in_the_trash
    }

    pub fn is_included(self) -> bool {
        self == InTheTrash::Included
    }
}

impl IdeaSummary {
    pub fn of(id: IdeaId, version: Version, idea: &Idea) -> Self {
        Self {
            id,
            version,
            project: idea.project().clone(),
            title: idea.title().clone(),
            in_the_trash: idea.is_trashed(),
        }
    }
}
