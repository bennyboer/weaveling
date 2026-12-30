use async_trait::async_trait;
use inbox::KeptHandler;
use notifications_core::NotificationsCore;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueNoticeListener;

/// The name the notice catalog is rebuilt under.
pub const NOTICE_CATALOG: &str = "notice-catalog";

/// The shape of the notice catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const NOTICE_CATALOG_SHAPE: u32 = 0;

/// The notice catalog rebuilt from the streams of the notices.
pub struct NoticeCatalogRebuild {
    notifications: NotificationsCore,
}

impl NoticeCatalogRebuild {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl Rebuild for NoticeCatalogRebuild {
    fn named(&self) -> &'static str {
        NOTICE_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueNoticeListener::NAME]
    }

    fn shape(&self) -> u32 {
        NOTICE_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.notifications.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .notifications
            .notice_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .notifications
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.notifications.recatalogue(id).await?)
    }
}
