use async_trait::async_trait;
use inbox::KeptHandler;
use projects_core::ProjectsCore;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueProjectsListener;

/// The name the project catalog is rebuilt under.
pub const PROJECT_CATALOG: &str = "project-catalog";

/// The shape of the project catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const PROJECT_CATALOG_SHAPE: u32 = 0;

/// The project catalog rebuilt from the streams of the projects.
pub struct ProjectCatalogRebuild {
    projects: ProjectsCore,
}

impl ProjectCatalogRebuild {
    pub fn new(projects: ProjectsCore) -> Self {
        Self { projects }
    }
}

#[async_trait]
impl Rebuild for ProjectCatalogRebuild {
    fn named(&self) -> &'static str {
        PROJECT_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueProjectsListener::NAME]
    }

    fn shape(&self) -> u32 {
        PROJECT_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.projects.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .projects
            .project_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .projects
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.projects.recatalogue(id).await?)
    }
}
