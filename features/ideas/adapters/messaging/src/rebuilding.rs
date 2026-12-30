use async_trait::async_trait;
use ideas_core::IdeasCore;
use inbox::KeptHandler;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueIdeasListener;

/// The name the idea catalog is rebuilt under.
pub const IDEA_CATALOG: &str = "idea-catalog";

/// The shape of the idea catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const IDEA_CATALOG_SHAPE: u32 = 0;

/// The idea catalog rebuilt from the streams of the ideas.
pub struct IdeaCatalogRebuild {
    ideas: IdeasCore,
}

impl IdeaCatalogRebuild {
    pub fn new(ideas: IdeasCore) -> Self {
        Self { ideas }
    }
}

#[async_trait]
impl Rebuild for IdeaCatalogRebuild {
    fn named(&self) -> &'static str {
        IDEA_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueIdeasListener::NAME]
    }

    fn shape(&self) -> u32 {
        IDEA_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.ideas.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .ideas
            .idea_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .ideas
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.ideas.recatalogue(id).await?)
    }
}
