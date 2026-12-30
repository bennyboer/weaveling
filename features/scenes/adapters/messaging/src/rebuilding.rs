use async_trait::async_trait;
use inbox::KeptHandler;
use rebuilds_support::{Failed, Rebuild};
use scenes_core::ScenesCore;

use crate::CatalogueScenesListener;

/// The name the scene catalog is rebuilt under.
pub const SCENE_CATALOG: &str = "scene-catalog";

/// The shape of the scene catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const SCENE_CATALOG_SHAPE: u32 = 1;

/// The scene catalog rebuilt from the scenes the store holds.
pub struct SceneCatalogRebuild {
    scenes: ScenesCore,
}

impl SceneCatalogRebuild {
    pub fn new(scenes: ScenesCore) -> Self {
        Self { scenes }
    }
}

#[async_trait]
impl Rebuild for SceneCatalogRebuild {
    fn named(&self) -> &'static str {
        SCENE_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueScenesListener::NAME]
    }

    fn shape(&self) -> u32 {
        SCENE_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.scenes.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .scenes
            .scene_ids_after(after, crate::rebuilding::page(at_most))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .scenes
            .catalogued_ids_after(after, crate::rebuilding::page(at_most))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.scenes.recatalogue(id).await?)
    }
}

fn page(at_most: u64) -> usize {
    usize::try_from(at_most).unwrap_or(usize::MAX)
}
