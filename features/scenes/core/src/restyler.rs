use async_trait::async_trait;
use quotation::QuotationMarks;

use crate::{SceneId, ScenesError};

#[async_trait]
pub trait SceneRestyler: Send + Sync {
    /// Restyles the scene for a change of the project's quotation marks.
    /// A scene that already took this change or a newer one is left as it is.
    /// A scene in the trash is restyled too, so it comes back with the project's marks.
    async fn restyle(
        &self,
        scene: SceneId,
        style: QuotationMarks,
        change: u64,
    ) -> Result<bool, ScenesError>;
}
