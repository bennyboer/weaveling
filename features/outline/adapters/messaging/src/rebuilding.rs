use async_trait::async_trait;
use inbox::KeptHandler;
use outline_core::OutlinesCore;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueOutlinesListener;

/// The name the outline catalog is rebuilt under.
pub const OUTLINE_CATALOG: &str = "outline-catalog";

/// The shape of the outline catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const OUTLINE_CATALOG_SHAPE: u32 = 0;

/// The outline catalog rebuilt from the streams of the outlines, with what each outline holds.
/// Only the refusals of `catalogue-outline` are let go of once it finished.
/// Those of `index-attachments` stay, because taking them in again also detaches what was deleted meanwhile.
pub struct OutlineCatalogRebuild {
    outlines: OutlinesCore,
}

impl OutlineCatalogRebuild {
    pub fn new(outlines: OutlinesCore) -> Self {
        Self { outlines }
    }
}

#[async_trait]
impl Rebuild for OutlineCatalogRebuild {
    fn named(&self) -> &'static str {
        OUTLINE_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueOutlinesListener::NAME]
    }

    fn shape(&self) -> u32 {
        OUTLINE_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.outlines.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .outlines
            .outline_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .outlines
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.outlines.recatalogue(id).await?)
    }
}
