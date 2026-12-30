use async_trait::async_trait;
use inbox::KeptHandler;
use readings_core::ReadingsCore;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueReadingCopiesListener;

/// The name the reading copy catalog is rebuilt under.
pub const READING_COPY_CATALOG: &str = "reading-copy-catalog";

/// The shape of the reading copy catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const READING_COPY_CATALOG_SHAPE: u32 = 0;

/// The reading copy catalog rebuilt from the streams of the reading copies.
pub struct ReadingCopyCatalogRebuild {
    readings: ReadingsCore,
}

impl ReadingCopyCatalogRebuild {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait]
impl Rebuild for ReadingCopyCatalogRebuild {
    fn named(&self) -> &'static str {
        READING_COPY_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueReadingCopiesListener::NAME]
    }

    fn shape(&self) -> u32 {
        READING_COPY_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.readings.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .readings
            .reading_copy_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .readings
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.readings.recatalogue(id).await?)
    }
}
